//! 設定視窗：左邊是分頁，右邊是一列一列的控制項。有哪些設定由使用的程式決定，
//! 這裡只負責畫出來，並把使用者選了什麼用字串送回去。

use crate::{
    card::from_middle,
    fonts::{self, Fonts},
    frame::{self, Behind, Content},
    painter::{Mark, Painter, Picture, Place, Rect, Sheet, GROUND, INK, WHITE},
    say,
    surface::Surface,
    text::{Rasterizer, Style},
    tween::Tween,
    Gpu,
};
use std::{
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    thread::JoinHandle,
    time::Instant,
};
use windows::{
    core::{Result, HSTRING},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            MonitorFromPoint, MonitorFromWindow, ScreenToClient, MONITOR_DEFAULTTONEAREST,
        },
        UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const WIDTH: f32 = 660.0;
const HEIGHT: f32 = 576.0;
/// 標題列、分頁、下緣的留白
const HEAD: f32 = 64.0;
const SIDE: f32 = 124.0;
const FOOT: f32 = 16.0;
/// 打開時離螢幕右下角多遠
const EDGE: f32 = 12.0;
/// 項目名稱和控制項從哪裡開始、控制項最寬多少
const LEFT: f32 = 156.0;
const CONTROL: f32 = 284.0;
const ROOM: f32 = 348.0;
const HIGH: f32 = 30.0;
const GAP: f32 = 6.0;
/// 滑桿右邊留給數字的寬度
const VALUE: f32 = 74.0;
const KNOB: f32 = 16.0;

/// 選到時送出 id。有顏色的畫成色塊，只有動作的項目 on 一律是 false
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub label: String,
    pub id: String,
    pub on: bool,
    pub color: Option<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Options(Vec<Choice>),
    Switch {
        id: String,
        on: bool,
    },
    /// 送出「key=數值」
    Slider {
        key: String,
        least: f64,
        most: f64,
        step: f64,
        value: f64,
        text: String,
        /// 軌道的漸層，空的就用一般的樣子
        track: Vec<[f32; 3]>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    /// 控制項下面的說明，可以是空的
    pub note: String,
    pub control: Control,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub name: String,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub title: String,
    pub tabs: Vec<Tab>,
}

/// 開著的設定視窗
pub struct Panel {
    hwnd: isize,
    view: Arc<Mutex<View>>,
    thread: JoinHandle<()>,
}

impl Panel {
    /// 使用者關掉視窗後，接收端會收到中斷
    pub fn open(fonts: PathBuf, view: View) -> Result<(Self, mpsc::Receiver<String>)> {
        let view = Arc::new(Mutex::new(view));
        let (shared, (picked, picks)) = (view.clone(), mpsc::channel());
        let (hwnd, thread) = frame::open("panel", true, true, move |hwnd| {
            State::new(hwnd, fonts, shared, picked)
        })?;
        Ok((Self { hwnd, view, thread }, picks))
    }

    pub fn alive(&self) -> bool {
        !self.thread.is_finished()
    }

    pub fn show(&self, view: View) {
        *self.view.lock().unwrap_or_else(|e| e.into_inner()) = view;
    }

    /// 已經開著時移到最前面
    pub fn front(&self) {
        let hwnd = HWND(self.hwnd as _);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE,
            );
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

// ---------- 排版 ----------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Close,
    Tab(usize),
    /// 第幾項的第幾個選擇
    Item(usize, usize),
}

/// 可以按的地方
struct Stop {
    rect: Rect,
    radius: f32,
    spot: Spot,
}

/// 排好的一頁。單位是縮放前的
#[derive(Default)]
struct Page {
    /// 不會捲動的部分
    frame: Vec<Mark>,
    /// 會捲動的部分，y 從 0 開始
    marks: Vec<Mark>,
    stops: Vec<Stop>,
    /// 內容總共多高
    high: f32,
}

pub(crate) fn plain(size: f32) -> Style {
    Style {
        face: fonts::plain(),
        size,
        vertical: false,
        wrap: 10_000.0,
        spacing: 0.0,
        leading: 1.4,
        center: false,
        trim: false,
    }
}

pub(crate) fn fill(rect: Rect, radius: f32, color: [f32; 3], alpha: f32) -> Mark {
    Mark::Fill {
        rect,
        radius,
        color,
        alpha,
        line: 0.0,
    }
}

/// 從下面一點的地方滑進來
fn enter(mark: &Mark, k: f32, from: f32) -> Mark {
    let mut mark = mark.clone();
    mark.put(&Place {
        y: from * (1.0 - k),
        ..Default::default()
    });
    mark.fade(k);
    mark
}

/// 舊的一頁變成新的一頁，走了 k。同一個位置的色塊和字慢慢移過去，新出現的滑進來
fn morph(from: &[Mark], to: &[Mark], k: f32) -> Vec<Mark> {
    if k >= 1.0 {
        return to.to_vec();
    }
    let mix = |a: f32, b: f32| a + (b - a) * k;
    let blend = |a: &[f32; 3], b: &[f32; 3]| std::array::from_fn(|i| mix(a[i], b[i]));
    let one = |(i, new): (usize, &Mark)| {
        let mut out = new.clone();
        match (from.get(i), &mut out) {
            (
                Some(Mark::Fill {
                    rect: r,
                    color: c,
                    alpha: a,
                    line: l,
                    ..
                }),
                Mark::Fill {
                    rect,
                    color,
                    alpha,
                    line,
                    ..
                },
            ) if l == line => {
                *rect = r.mix(rect, k);
                *color = blend(c, color);
                *alpha = mix(*a, *alpha);
            }
            (
                Some(Mark::Word {
                    text: t,
                    at: p,
                    color: c,
                    alpha: a,
                    ..
                }),
                Mark::Word {
                    text,
                    at,
                    color,
                    alpha,
                    ..
                },
            ) if t == text || (p.0 - at.0).hypot(p.1 - at.1) < 8.0 => {
                *at = (mix(p.0, at.0), mix(p.1, at.1));
                *color = blend(c, color);
                *alpha = mix(*a, *alpha);
            }
            _ => return enter(new, k, 10.0),
        }
        out
    };
    to.iter().enumerate().map(one).collect()
}

fn arrange(view: &View, tab: usize, text: &Rasterizer) -> Result<Page> {
    let mut page = Page::default();
    /// 字在範圍裡垂直置中，center 時水平也置中；回傳寬度
    fn word(
        text: &Rasterizer,
        to: &mut Vec<Mark>,
        words: &str,
        style: Style,
        (rect, center): (Rect, bool),
        (color, alpha): ([f32; 3], f32),
    ) -> Result<()> {
        let (w, h) = text.measure(words, &style)?;
        let x = rect.x + if center { (rect.w - w) / 2.0 } else { 0.0 };
        to.push(Mark::Word {
            text: words.into(),
            style,
            at: (x, rect.y + (rect.h - h) / 2.0),
            color,
            alpha,
        });
        Ok(())
    }

    let title = Style {
        face: fonts::title(),
        ..plain(24.0)
    };
    let rect = Rect::new(26.0, 10.0, 300.0, HEAD - 14.0);
    word(
        text,
        &mut page.frame,
        &view.title,
        title,
        (rect, false),
        (WHITE, 1.0),
    )?;
    let rect = Rect::new(WIDTH - 46.0, 16.0, 32.0, 32.0);
    word(
        text,
        &mut page.frame,
        "×",
        plain(20.0),
        (rect, true),
        (WHITE, 0.8),
    )?;
    page.stops.push(Stop {
        rect,
        radius: 8.0,
        spot: Spot::Close,
    });
    let tab_at = |i: usize| Rect::new(14.0, HEAD + i as f32 * 40.0, SIDE - 14.0, 34.0);
    // 先畫底色，每一頁的順序才一樣，換頁時會滑過去
    let rect = tab_at(tab);
    page.frame.push(fill(rect, 8.0, WHITE, 0.12));
    let bar = Rect::new(rect.x, rect.y + 9.0, 3.0, rect.h - 18.0);
    page.frame.push(fill(bar, 1.5, WHITE, 1.0));
    for (i, t) in view.tabs.iter().enumerate() {
        let rect = tab_at(i);
        let on = i == tab;
        let place = Rect::new(rect.x + 14.0, rect.y, rect.w, rect.h);
        let look = (WHITE, if on { 1.0 } else { 0.7 });
        word(
            text,
            &mut page.frame,
            &t.name,
            plain(14.5),
            (place, false),
            look,
        )?;
        page.stops.push(Stop {
            rect,
            radius: 8.0,
            spot: Spot::Tab(i),
        });
    }

    let mut y = 4.0;
    let items = view.tabs.get(tab).map_or(&[][..], |t| &t.items);
    for (i, item) in items.iter().enumerate() {
        let to = &mut page.marks;
        let label = Style {
            wrap: CONTROL - LEFT - 10.0,
            ..plain(14.0)
        };
        let rect = Rect::new(LEFT, y, label.wrap, HIGH);
        word(text, to, &item.label, label, (rect, false), (WHITE, 0.92))?;
        match &item.control {
            Control::Options(choices) => {
                let mut x = CONTROL;
                for (k, choice) in choices.iter().enumerate() {
                    let w = match choice.color {
                        Some(_) => HIGH,
                        None => text.measure(&choice.label, &plain(13.5))?.0.ceil() + 24.0,
                    };
                    if x > CONTROL && x + w > CONTROL + ROOM {
                        (x, y) = (CONTROL, y + HIGH + GAP);
                    }
                    let rect = Rect::new(x, y, w, HIGH);
                    let radius = if choice.color.is_some() {
                        HIGH / 2.0
                    } else {
                        8.0
                    };
                    if let Some(sample) = choice.color {
                        let inner = Rect::new(x + 5.0, y + 5.0, HIGH - 10.0, HIGH - 10.0);
                        to.push(fill(inner, inner.w / 2.0, sample, 1.0));
                        let ring = Rect::new(x + 1.0, y + 1.0, HIGH - 2.0, HIGH - 2.0);
                        to.push(Mark::Fill {
                            rect: ring.zoom(if choice.on { 1.0 } else { 0.7 }),
                            radius: radius - 1.0,
                            color: WHITE,
                            alpha: choice.on as u8 as f32,
                            line: 2.0,
                        });
                    } else {
                        let (back, front) = match choice.on {
                            true => ((WHITE, 1.0), (INK, 1.0)),
                            false => ((WHITE, 0.09), (WHITE, 0.9)),
                        };
                        to.push(fill(rect, radius, back.0, back.1));
                        word(text, to, &choice.label, plain(13.5), (rect, true), front)?;
                    }
                    page.stops.push(Stop {
                        rect,
                        radius,
                        spot: Spot::Item(i, k),
                    });
                    x += w + GAP;
                }
            }
            Control::Switch { on, .. } => {
                let rect = Rect::new(CONTROL, y + 3.0, 44.0, 24.0);
                let (back, knob, x) = match on {
                    true => ((WHITE, 1.0), INK, rect.x + 23.0),
                    false => ((WHITE, 0.2), WHITE, rect.x + 3.0),
                };
                to.push(fill(rect, 12.0, back.0, back.1));
                let knob_at = Rect::new(x, rect.y + 3.0, 18.0, 18.0);
                to.push(fill(knob_at, 9.0, knob, 0.95));
                page.stops.push(Stop {
                    rect,
                    radius: 12.0,
                    spot: Spot::Item(i, 0),
                });
            }
            Control::Slider {
                least,
                most,
                value,
                text: value_text,
                track,
                ..
            } => {
                let rect = Rect::new(CONTROL, y, ROOM - VALUE, HIGH);
                let part = ((value - least) / (most - least)).clamp(0.0, 1.0) as f32;
                let line = Rect::new(rect.x, y + HIGH / 2.0 - 2.0, rect.w, 4.0);
                let knob = rect.x + part * (rect.w - KNOB);
                if track.is_empty() {
                    to.push(fill(line, 2.0, WHITE, 0.2));
                    let sung = Rect::new(line.x, line.y, knob - rect.x + KNOB / 2.0, 4.0);
                    to.push(fill(sung, 2.0, WHITE, 1.0));
                }
                let w = line.w / track.len().max(1) as f32;
                for (k, sample) in track.iter().enumerate() {
                    let x = line.x + k as f32 * w;
                    // 每段疊到下一段一點，中間才沒有縫
                    let rest = (line.x + line.w - x).min(w + 1.0);
                    to.push(fill(
                        Rect::new(x, line.y - 1.0, rest, 6.0),
                        0.0,
                        *sample,
                        1.0,
                    ));
                }
                let knob = Rect::new(knob, y + (HIGH - KNOB) / 2.0, KNOB, KNOB);
                to.push(fill(knob, KNOB / 2.0, WHITE, 1.0));
                let place = Rect::new(rect.x + rect.w + 12.0, y, VALUE, HIGH);
                let look = (WHITE, 0.8);
                word(text, to, value_text, plain(13.0), (place, false), look)?;
                page.stops.push(Stop {
                    rect,
                    radius: 8.0,
                    spot: Spot::Item(i, 0),
                });
            }
        }
        y += HIGH;
        if !item.note.is_empty() {
            let style = Style {
                wrap: ROOM,
                ..plain(12.0)
            };
            let h = text.measure(&item.note, &style)?.1;
            page.marks.push(Mark::Word {
                text: item.note.clone(),
                style,
                at: (CONTROL, y + 4.0),
                color: WHITE,
                alpha: 0.58,
            });
            y += h + 4.0;
        }
        y += 16.0;
    }
    page.high = y;
    Ok(page)
}

// ---------- 操作 ----------

/// 視窗裡的狀態，不碰系統
struct Desk {
    view: View,
    tab: usize,
    page: Page,
    /// 視窗的高度，螢幕太矮時會比 HEIGHT 小
    high: f32,
    scroll: Tween,
    /// 按著哪裡
    down: Option<Spot>,
    /// 鍵盤操作到哪裡；用滑鼠時不顯示
    focus: Option<Spot>,
    /// 拖滑桿時上次送出的內容，沒變就不用再送
    sent: String,
    /// 換成現在這一頁之前的樣子，以及變了多少
    old: [Vec<Mark>; 2],
    change: Tween,
    /// 換分頁時往哪個方向滑，0 是同一頁
    turned: f32,
    /// 每個按鈕亮起的程度
    lit: Vec<(Spot, Tween)>,
    /// 鍵盤的框線在哪裡（x、y、寬、高）和不透明度
    ring: [Tween; 5],
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    /// 下一項或上一項
    Next(isize),
    /// 同一項裡的下一個或上一個，滑桿則是增減
    Move(isize),
    Enter,
}

impl Desk {
    fn new(view: View, high: f32, text: &Rasterizer) -> Result<Self> {
        Ok(Self {
            page: arrange(&view, 0, text)?,
            view,
            tab: 0,
            high,
            scroll: Tween::default(),
            down: None,
            focus: None,
            sent: String::new(),
            old: Default::default(),
            change: Tween::at(1.0),
            turned: 0.0,
            lit: Vec::new(),
            ring: Default::default(),
        })
    }

    /// 現在看到的樣子：固定的部分、會捲動的部分
    fn shown(&self, now: f64) -> [Vec<Mark>; 2] {
        let k = self.change.get(now);
        let frame = morph(&self.old[0], &self.page.frame, k);
        if self.turned == 0.0 || k >= 1.0 {
            return [frame, morph(&self.old[1], &self.page.marks, k)];
        }
        // 換頁：舊的滑走，新的由上而下一項一項跟著進來
        let mut marks: Vec<Mark> = Vec::new();
        let gone = (1.0 - k * 1.6).max(0.0);
        if gone > 0.0 {
            let away = -22.0 * self.turned;
            marks.extend(self.old[1].iter().map(|m| enter(m, gone, away)));
        }
        marks.extend(self.page.marks.iter().map(|m| {
            let y = match m {
                Mark::Fill { rect, .. } => rect.y,
                Mark::Word { at, .. } => at.1,
                Mark::Shape { .. } => 0.0,
            };
            let late = (y / HEIGHT).clamp(0.0, 1.0) * 0.5;
            let k = ((k - late) / (1.0 - late)).clamp(0.0, 1.0);
            enter(m, k, 34.0 * self.turned)
        }));
        [frame, marks]
    }

    fn animate(&mut self, now: f64, turned: f32, length: f64) {
        self.old = self.shown(now);
        self.turned = turned;
        self.change = Tween::default();
        self.change.go(1.0, now, length);
    }

    fn set(&mut self, view: View, text: &Rasterizer, now: f64) -> Result<()> {
        let sliding = match self.down {
            Some(Spot::Item(i, _)) => matches!(self.control(i), Some(Control::Slider { .. })),
            _ => false,
        };
        // 拖滑桿時要緊跟著滑鼠
        self.animate(now, 0.0, if sliding { 0.06 } else { 0.26 });
        self.page = arrange(&view, self.tab, text)?;
        self.view = view;
        // 項目變少時，原本的位置可能已經不在了
        self.focus = self.focus.filter(|f| self.stop(*f).is_some());
        Ok(())
    }

    fn body(&self) -> Rect {
        Rect::new(SIDE, HEAD, WIDTH - SIDE, self.high - HEAD - FOOT)
    }

    fn stop(&self, spot: Spot) -> Option<&Stop> {
        self.page.stops.iter().find(|s| s.spot == spot)
    }

    /// 按鈕在視窗裡的位置
    fn place(&self, stop: &Stop, now: f64) -> Rect {
        let mut rect = stop.rect;
        if let Spot::Item(..) = stop.spot {
            rect.y += HEAD - self.scroll.get(now);
        }
        rect
    }

    fn spot_at(&self, (x, y): (f32, f32), now: f64) -> Option<Spot> {
        let hit = |s: &&Stop| {
            let shown = !matches!(s.spot, Spot::Item(..)) || self.body().contains(x, y);
            shown && self.place(s, now).contains(x, y)
        };
        self.page.stops.iter().find(hit).map(|s| s.spot)
    }

    fn scroll_to(&mut self, y: f32, now: f64, time: f64) {
        let most = (self.page.high - self.body().h).max(0.0);
        self.scroll.go(y.clamp(0.0, most), now, time);
    }

    fn wheel(&mut self, steps: f32, now: f64) {
        self.scroll_to(self.scroll.get(now + 1.0) - steps * 70.0, now, 0.18);
    }

    fn control(&self, item: usize) -> Option<&Control> {
        let tab = self.view.tabs.get(self.tab)?;
        tab.items.get(item).map(|i| &i.control)
    }

    fn turn(&mut self, tab: usize, text: &Rasterizer, now: f64) -> Result<()> {
        if tab == self.tab {
            return Ok(());
        }
        self.animate(now, if tab > self.tab { 1.0 } else { -1.0 }, 0.42);
        let shift = self.scroll.get(now);
        for m in &mut self.old[1] {
            m.put(&Place {
                y: -shift,
                ..Default::default()
            });
        }
        self.tab = tab;
        self.scroll = Tween::default();
        self.page = arrange(&self.view, tab, text)?;
        Ok(())
    }

    /// 執行一個位置的動作，回傳要送出的內容
    fn act(&mut self, spot: Spot, text: &Rasterizer, now: f64) -> Result<Option<String>> {
        Ok(match spot {
            Spot::Close => None,
            Spot::Tab(i) => {
                self.turn(i, text, now)?;
                None
            }
            Spot::Item(i, k) => match self.control(i) {
                Some(Control::Options(choices)) => choices.get(k).map(|c| c.id.clone()),
                Some(Control::Switch { id, .. }) => Some(id.clone()),
                _ => None,
            },
        })
    }

    /// 滑桿的把手跟到滑鼠的位置
    fn slide(&mut self, x: f32) -> Option<String> {
        let spot @ Spot::Item(i, _) = self.down? else {
            return None;
        };
        let rect = self.stop(spot)?.rect;
        let Some(Control::Slider { least, most, .. }) = self.control(i) else {
            return None;
        };
        let part = ((x - rect.x - KNOB / 2.0) / (rect.w - KNOB)).clamp(0.0, 1.0) as f64;
        let id = self.slider(i, least + part * (most - least))?;
        (id != self.sent).then(|| {
            self.sent = id.clone();
            id
        })
    }

    /// 收到最近的刻度
    fn slider(&self, item: usize, to: f64) -> Option<String> {
        let Control::Slider {
            key,
            least,
            most,
            step,
            ..
        } = self.control(item)?
        else {
            return None;
        };
        let value = least + ((to - least) / step).round() * step;
        // 去掉 0.1 累加出來的誤差，加 0.0 是為了把 -0.0 變成 0.0
        let value = (value.clamp(*least, *most) * 1000.0).round() / 1000.0 + 0.0;
        Some(format!("{key}={value}"))
    }

    fn key(&mut self, key: Key, text: &Rasterizer, now: f64) -> Result<Option<String>> {
        let items = self.view.tabs.get(self.tab).map_or(0, |t| t.items.len());
        let Some(focus) = self.focus else {
            self.focus = Some(Spot::Tab(self.tab));
            return Ok(None);
        };
        let mut out = None;
        match (key, focus) {
            (Key::Next(by), _) => {
                // 分頁算第 0 項
                let at = match focus {
                    Spot::Item(i, _) => i + 1,
                    _ => 0,
                };
                let next = (at as isize + by).rem_euclid(items as isize + 1) as usize;
                self.focus = Some(match next {
                    0 => Spot::Tab(self.tab),
                    n => {
                        let on = match self.control(n - 1) {
                            Some(Control::Options(c)) => c.iter().position(|c| c.on),
                            _ => None,
                        };
                        Spot::Item(n - 1, on.unwrap_or(0))
                    }
                });
            }
            (Key::Move(by), Spot::Tab(i)) => {
                let to = (i as isize + by).clamp(0, self.view.tabs.len() as isize - 1) as usize;
                self.turn(to, text, now)?;
                self.focus = Some(Spot::Tab(to));
            }
            (Key::Move(by), Spot::Item(i, k)) => {
                if let Some(Control::Slider { value, step, .. }) = self.control(i) {
                    out = self.slider(i, value + step * by as f64);
                } else {
                    let to = Spot::Item(i, k.saturating_add_signed(by));
                    if self.stop(to).is_some() {
                        self.focus = Some(to);
                    }
                }
            }
            (Key::Enter, spot) => out = self.act(spot, text, now)?,
            _ => {}
        }
        // 捲到看得見的地方
        if let Some(stop) = self.focus.and_then(|f| self.stop(f)) {
            if let Spot::Item(..) = stop.spot {
                let (top, bottom) = (stop.rect.y - 12.0, stop.rect.y + stop.rect.h + 44.0);
                let (at, room) = (self.scroll.get(now + 1.0), self.body().h);
                if top < at {
                    self.scroll_to(top, now, 0.18);
                } else if bottom > at + room {
                    self.scroll_to(bottom - room, now, 0.18);
                }
            }
        }
        Ok(out)
    }

    fn picture(
        &mut self,
        size: (u32, u32),
        scale: f32,
        over: Option<Spot>,
        card: f32,
        now: f64,
    ) -> Picture {
        let body = self.body();
        let shift = self.scroll.get(now);
        let [mut frame, mut marks] = self.shown(now);
        for m in &mut marks {
            m.put(&Place {
                y: HEAD - shift,
                ..Default::default()
            });
        }
        // 滑鼠移上去的亮起，離開的慢慢暗掉
        if let Some(spot) = over.filter(|o| self.down.is_none_or(|d| d == *o)) {
            if self.lit.iter().all(|l| l.0 != spot) {
                self.lit.push((spot, Tween::default()));
            }
        }
        for (spot, light) in &mut self.lit {
            let on = over == Some(*spot) && self.down.is_none_or(|d| d == *spot);
            let to = match (on, self.down.is_some()) {
                (false, _) => 0.0,
                (_, true) => 0.22,
                _ => 0.12,
            };
            light.go(to, now, 0.16);
        }
        self.lit
            .retain(|l| l.1.get(now) > 0.0 || l.1.moving(now) || over == Some(l.0));
        // 鍵盤的框線滑到下一個位置
        let target = self.focus.and_then(|f| self.stop(f));
        let target = target.map(|s| (self.place(s, now + 1.0), s.radius, s.spot));
        if let Some((r, ..)) = target {
            let time = if self.ring[4].get(now) > 0.0 {
                0.2
            } else {
                0.0
            };
            for (t, to) in self.ring.iter_mut().zip([r.x, r.y, r.w, r.h]) {
                t.go(to, now, time);
            }
        }
        self.ring[4].go(if target.is_some() { 0.9 } else { 0.0 }, now, 0.14);
        for stop in &self.page.stops {
            let rect = self.place(stop, now);
            let to = match stop.spot {
                Spot::Item(..) => &mut marks,
                _ => &mut frame,
            };
            let slider = match stop.spot {
                Spot::Item(i, _) => matches!(self.control(i), Some(Control::Slider { .. })),
                _ => false,
            };
            let light = self.lit.iter().find(|l| l.0 == stop.spot);
            let light = light.map_or(0.0, |l| l.1.get(now));
            if light > 0.0 && !slider {
                to.push(fill(rect, stop.radius, WHITE, light));
            }
        }
        if let Some((_, radius, spot)) = target {
            let [x, y, w, h, alpha] = self.ring.map(|t| t.get(now));
            let to = match spot {
                Spot::Item(..) => &mut marks,
                _ => &mut frame,
            };
            to.push(Mark::Fill {
                rect: Rect::new(x - 2.0, y - 2.0, w + 4.0, h + 4.0),
                radius: radius + 2.0,
                color: WHITE,
                alpha,
                line: 1.5,
            });
        }
        if self.page.high > body.h {
            let h = body.h * body.h / self.page.high;
            let y = body.y + shift / self.page.high * body.h;
            let thumb = Rect::new(WIDTH - 10.0, y, 4.0, h);
            marks.push(fill(thumb, 2.0, WHITE, 0.25));
        }
        let sheet = |clip, marks| Sheet {
            clip,
            opacity: 1.0,
            marks,
        };
        Picture {
            size,
            scale,
            color: WHITE,
            slab: true,
            ground: GROUND,
            panel: 0.98,
            radius: 14.0,
            opacity: card,
            place: from_middle(size, scale, 0.94 + 0.06 * card),
            sheets: vec![
                sheet(Rect::new(0.0, 0.0, WIDTH, self.high), frame),
                sheet(body, marks),
            ],
            ..Default::default()
        }
    }
}

/// 測試用：某一頁完全展開的樣子
#[cfg(any(test, feature = "testing"))]
pub fn sample_picture(text: &Rasterizer, view: View, tab: usize, scale: f32) -> Picture {
    let mut desk = Desk::new(view, HEIGHT, text).unwrap();
    desk.turn(tab, text, -9.0).unwrap();
    desk.high = HEAD + FOOT + desk.page.high.max(200.0);
    desk.focus = Some(Spot::Item(0, 0));
    let size = |v: f32| (v * scale).round() as u32;
    let size = (size(WIDTH), size(desk.high));
    desk.picture(size, scale, None, 1.0, -1.0);
    desk.picture(size, scale, None, 1.0, 0.0)
}

// ---------- 視窗 ----------

struct State {
    hwnd: HWND,
    shared: Arc<Mutex<View>>,
    picked: mpsc::Sender<String>,
    painter: Painter,
    surface: Surface,
    desk: Desk,
    scale: f32,
    /// 已經放到右下角了；之後由使用者拖曳
    placed: bool,
    clock: Instant,
    behind: Behind,
    card: Tween,
    begun: bool,
    leaving: bool,
    last: Option<Picture>,
}

impl State {
    fn new(
        hwnd: HWND,
        fonts: PathBuf,
        shared: Arc<Mutex<View>>,
        picked: mpsc::Sender<String>,
    ) -> Result<Self> {
        let gpu = Gpu::new()?;
        let surface = Surface::new(&gpu, hwnd, (400, 200))?;
        let painter = Painter::new(gpu, Fonts::new(&fonts)?)?;
        let view = shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // 開在滑鼠所在的螢幕，先移過去才讀得到那裡的縮放比例
        let mut at = POINT::default();
        let r = unsafe {
            let _ = GetCursorPos(&mut at);
            frame::work_area(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST))?
        };
        let middle = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        unsafe {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE;
            SetWindowPos(hwnd, None, middle.0, middle.1, 0, 0, flags)?;
            let _ = SetWindowTextW(
                hwnd,
                &HSTRING::from(say!("詞島：{}", "Lyrisle: {}", "Lyrisle：{}", view.title)),
            );
        }
        Ok(Self {
            behind: Behind::new(hwnd),
            hwnd,
            shared,
            picked,
            desk: Desk::new(view, HEIGHT, &painter.text)?,
            painter,
            surface,
            scale: 0.0,
            placed: false,
            clock: Instant::now(),
            card: Tween::default(),
            begun: false,
            leaving: false,
            last: None,
        })
    }

    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    /// 縮放比例改變時換成對應的大小，螢幕放不下就縮短，內容改成捲動
    fn resize(&mut self, scale: f32) -> Result<()> {
        self.scale = scale;
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut r)?;
            let area = frame::work_area(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST))?;
            let most = (area.bottom - area.top) as f32 / scale - 24.0;
            self.desk.high = HEIGHT.min(most).max(HEAD + FOOT + 100.0);
            let px = |v: f32| (v * scale).round() as i32;
            let (w, h) = (px(WIDTH), px(self.desk.high));
            let (x, y) = match std::mem::replace(&mut self.placed, true) {
                false => (area.right - w - px(EDGE), area.bottom - h - px(EDGE)),
                true => (r.left, r.top),
            };
            SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE)
        }
    }

    fn at(&self, p: POINT) -> (f32, f32) {
        (p.x as f32 / self.scale, p.y as f32 / self.scale)
    }

    fn send(&self, id: Option<String>) {
        if let Some(id) = id.filter(|_| !self.leaving) {
            let _ = self.picked.send(id);
        }
    }

    fn leave(&mut self) {
        self.leaving = true;
        self.card.go(0.0, self.now(), 0.18);
    }

    fn key(&mut self, code: u16) -> Result<()> {
        let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let key = match VIRTUAL_KEY(code) {
            VK_ESCAPE => {
                self.leave();
                return Ok(());
            }
            VK_TAB => Key::Next(if back { -1 } else { 1 }),
            VK_RIGHT => Key::Move(1),
            VK_LEFT => Key::Move(-1),
            VK_DOWN | VK_UP => {
                // 滑桿往上是增加，其他的往下是下一個
                let slider = match self.desk.focus {
                    Some(Spot::Item(i, _)) => {
                        matches!(self.desk.control(i), Some(Control::Slider { .. }))
                    }
                    _ => false,
                };
                let down = VIRTUAL_KEY(code) == VK_DOWN;
                Key::Move(if down != slider { 1 } else { -1 })
            }
            VK_SPACE | VK_RETURN => Key::Enter,
            _ => return Ok(()),
        };
        let now = self.now();
        let id = self.desk.key(key, &self.painter.text, now)?;
        self.send(id);
        Ok(())
    }
}

impl Content for State {
    fn step(&mut self) -> Result<()> {
        let now = self.now();
        if self.leaving && !self.card.moving(now) {
            unsafe { PostQuitMessage(0) };
            return Ok(());
        }
        let next = self
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if next != self.desk.view {
            self.desk.set(next, &self.painter.text, now)?;
        }
        let scale = unsafe { GetDpiForWindow(self.hwnd) as f32 / 96.0 };
        if scale != self.scale {
            self.resize(scale)?;
        }
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut r)? };
        let (_, changed) = self.behind.look(&mut self.painter, &r)?;
        if !self.begun {
            // 稍等第一張畫面，才不會先看到沒有玻璃的樣子
            if self.behind.waiting() && now < 0.2 {
                return Ok(());
            }
            self.begun = true;
            self.card.go(1.0, now, 0.25);
        }
        let size = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        let over = frame::cursor(self.hwnd).and_then(|p| self.desk.spot_at(self.at(p), now));
        let picture = self
            .desk
            .picture(size, scale, over, self.card.get(now), now);
        if !changed && self.last.as_ref() == Some(&picture) {
            return Ok(());
        }
        self.surface.resize(size)?;
        self.painter.paint(&picture, &self.surface.target()?)?;
        self.surface.present()?;
        self.last = Some(picture);
        Ok(())
    }

    unsafe fn handle(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let now = self.now();
        match msg {
            WM_NCHITTEST => {
                let mut at = frame::point(l);
                let _ = ScreenToClient(self.hwnd, &mut at);
                // 沒有控制項的地方都當成標題列，拖曳由系統處理
                let hit = match self.desk.spot_at(self.at(at), now) {
                    Some(_) => HTCLIENT,
                    None => HTCAPTION,
                };
                return Some(LRESULT(hit as isize));
            }
            WM_SETCURSOR => {
                let at = frame::cursor(self.hwnd).map(|p| self.at(p));
                let shape = match at.and_then(|at| self.desk.spot_at(at, now)) {
                    Some(_) => IDC_HAND,
                    None => IDC_ARROW,
                };
                SetCursor(LoadCursorW(None, shape).ok());
                return Some(LRESULT(1));
            }
            // 在標題列上連按兩下會放大視窗
            WM_NCLBUTTONDBLCLK => {}
            WM_MOUSEWHEEL => {
                self.desk.wheel((w.0 >> 16) as i16 as f32 / 120.0, now);
            }
            WM_LBUTTONDOWN => {
                SetCapture(self.hwnd);
                let at = self.at(frame::point(l));
                self.desk.focus = None;
                self.desk.sent.clear();
                self.desk.down = self.desk.spot_at(at, now);
                let id = self.desk.slide(at.0);
                self.send(id);
            }
            WM_MOUSEMOVE if self.desk.down.is_some() => {
                let id = self.desk.slide(self.at(frame::point(l)).0);
                self.send(id);
            }
            WM_LBUTTONUP => {
                let at = self.at(frame::point(l));
                let pressed = self.desk.down.take();
                let same = pressed.filter(|_| self.desk.spot_at(at, now) == pressed);
                // 放開滑鼠時系統會再通知一次，先還回狀態才不會卡住
                let _ = ReleaseCapture();
                match same {
                    Some(Spot::Close) => self.leave(),
                    Some(spot) => match self.desk.act(spot, &self.painter.text, now) {
                        Ok(id) => self.send(id),
                        Err(e) => eprintln!("設定視窗換頁失敗：{e}"),
                    },
                    None => {}
                }
            }
            WM_KEYDOWN => {
                if let Err(e) = self.key(w.0 as u16) {
                    eprintln!("設定視窗換頁失敗：{e}");
                }
            }
            WM_CLOSE => self.leave(),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    fn item(label: &str, control: Control) -> Item {
        Item {
            label: label.into(),
            note: String::new(),
            control,
        }
    }

    fn view() -> View {
        let choice = |label: &str, on| Choice {
            label: label.into(),
            id: format!("font={label}"),
            on,
            color: None,
        };
        let slider = Control::Slider {
            key: "lead".into(),
            least: -1.0,
            most: 1.0,
            step: 0.1,
            value: 0.2,
            text: "0.2".into(),
            track: Vec::new(),
        };
        let mut items = vec![
            item(
                "字體",
                Control::Options(vec![choice("a", false), choice("b", true)]),
            ),
            item(
                "翻譯",
                Control::Switch {
                    id: "translation".into(),
                    on: true,
                },
            ),
            item("時間", slider),
        ];
        let more = items[1].clone();
        items.extend(std::iter::repeat_n(more, 14));
        let tab = |name: &str, items| Tab {
            name: name.into(),
            items,
        };
        View {
            title: "設定".into(),
            tabs: vec![tab("一", items.clone()), tab("二", items[..1].to_vec())],
        }
    }

    #[test]
    fn everything_can_be_reached_and_changed_with_the_keyboard() {
        let bench = Bench::new();
        let text = &bench.painter.text;
        let mut desk = Desk::new(view(), HEIGHT, text).unwrap();
        let mut now = 0.0;
        let mut key = |desk: &mut Desk, key| {
            now += 1.0;
            desk.key(key, text, now).unwrap()
        };
        key(&mut desk, Key::Next(1)); // 第一次按只是顯示目前在哪裡
        assert_eq!(desk.focus, Some(Spot::Tab(0)));
        key(&mut desk, Key::Next(1));
        // 從目前選的那個開始
        assert_eq!(desk.focus, Some(Spot::Item(0, 1)));
        key(&mut desk, Key::Move(1)); // 已經是最後一個
        key(&mut desk, Key::Move(-1));
        assert_eq!(key(&mut desk, Key::Enter).as_deref(), Some("font=a"));
        key(&mut desk, Key::Next(1));
        assert_eq!(key(&mut desk, Key::Enter).as_deref(), Some("translation"));
        key(&mut desk, Key::Next(1));
        assert_eq!(key(&mut desk, Key::Move(1)).as_deref(), Some("lead=0.3"));
        assert_eq!(key(&mut desk, Key::Move(-1)).as_deref(), Some("lead=0.1"));
        // 走過每一項，走到的都要在看得見的範圍裡
        for i in 3..17 {
            key(&mut desk, Key::Next(1));
            assert_eq!(desk.focus, Some(Spot::Item(i, 0)));
            let rect = desk.place(desk.stop(desk.focus.unwrap()).unwrap(), 1e6);
            let body = desk.body();
            assert!(
                rect.y >= body.y && rect.y + rect.h <= body.y + body.h,
                "{i}"
            );
        }
        key(&mut desk, Key::Next(1));
        assert_eq!(desk.focus, Some(Spot::Tab(0)));
        key(&mut desk, Key::Move(1));
        assert_eq!((desk.tab, desk.scroll.get(1e6)), (1, 0.0));
    }

    #[test]
    fn dragging_a_slider_sends_each_step_once() {
        let bench = Bench::new();
        let mut desk = Desk::new(view(), HEIGHT, &bench.painter.text).unwrap();
        let spot = Spot::Item(2, 0);
        let rect = desk.stop(spot).unwrap().rect;
        desk.down = Some(spot);
        assert_eq!(desk.slide(rect.x - 50.0).as_deref(), Some("lead=-1"));
        assert_eq!(desk.slide(rect.x - 60.0), None);
        let middle = rect.x + rect.w / 2.0;
        assert_eq!(desk.slide(middle).as_deref(), Some("lead=0")); // 不能是 -0
        assert_eq!(desk.slide(middle + 1.0), None);
        assert_eq!(desk.slide(9999.0).as_deref(), Some("lead=1"));
        // 開關不會被當成滑桿
        desk.down = Some(Spot::Item(1, 0));
        assert_eq!(desk.slide(middle), None);
    }

    #[test]
    fn controls_scrolled_out_of_sight_cannot_be_pressed() {
        let bench = Bench::new();
        let mut desk = Desk::new(view(), 300.0, &bench.painter.text).unwrap();
        let first = desk.place(desk.stop(Spot::Item(0, 0)).unwrap(), 0.0);
        let at = (first.x + 2.0, first.y + 2.0);
        assert_eq!(desk.spot_at(at, 0.0), Some(Spot::Item(0, 0)));
        for _ in 0..99 {
            desk.wheel(-1.0, 0.0);
        }
        // 捲到底就停
        let last = desk.place(desk.stop(Spot::Item(16, 0)).unwrap(), 9.0);
        assert!(last.y + last.h <= desk.body().y + desk.body().h);
        // 標題列後面的不能按到
        for y in 0..HEAD as i32 {
            let hit = desk.spot_at((first.x + 2.0, y as f32), 9.0);
            assert!(!matches!(hit, Some(Spot::Item(..))), "{y}");
        }
    }

    #[test]
    fn changes_glide_and_settle_on_the_new_page() {
        let bench = Bench::new();
        let text = &bench.painter.text;
        let mut desk = Desk::new(view(), HEIGHT, text).unwrap();
        let knob = |desk: &Desk, now: f64| {
            let marks = desk.shown(now)[1].clone();
            let knobs = marks.into_iter().filter_map(|m| match m {
                Mark::Fill { rect, .. } if rect.w == 18.0 => Some(rect.x),
                _ => None,
            });
            knobs.collect::<Vec<_>>()[0]
        };
        let on = knob(&desk, 0.0);
        let mut next = view();
        next.tabs[0].items[1].control = Control::Switch {
            id: "translation".into(),
            on: false,
        };
        desk.set(next, text, 1.0).unwrap();
        // 開關的圓點滑過去，不是跳過去
        let (start, middle, end) = (knob(&desk, 1.0), knob(&desk, 1.03), knob(&desk, 2.0));
        assert_eq!(start, on);
        assert!(end < middle && middle < on, "{end} {middle} {on}");
        // 換頁途中兩頁都看得到，停下來後只剩新的
        desk.turn(1, text, 3.0).unwrap();
        assert!(desk.shown(3.05)[1].len() > desk.page.marks.len());
        assert_eq!(desk.shown(4.0)[1], desk.page.marks);
    }

    /// 會真的跳出一個視窗一下子，所以平常不跑：
    /// cargo test -p render real_panel -- --ignored
    #[test]
    #[ignore]
    fn real_panel() {
        // 測試的執行緒不看縮放比例的話，讀到的位置會被換算過
        use windows::Win32::UI::HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let fonts = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fonts").into();
        let (panel, picks) = Panel::open(fonts, view()).unwrap();
        let hwnd = HWND(panel.hwnd as _);
        let wait = || std::thread::sleep(std::time::Duration::from_millis(500));
        let press = |key: VIRTUAL_KEY| unsafe {
            PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(0)).unwrap()
        };
        wait();
        assert!(panel.alive() && unsafe { IsWindowVisible(hwnd).as_bool() });
        unsafe {
            let mut r = RECT::default();
            GetWindowRect(hwnd, &mut r).unwrap();
            let area = frame::work_area(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)).unwrap();
            let gap = (EDGE * GetDpiForWindow(hwnd) as f32 / 96.0).round() as i32;
            // 工作區不含工作列，所以不會被它蓋住
            assert_eq!((area.right - r.right, area.bottom - r.bottom), (gap, gap));
            assert!(r.top >= area.top);
        }
        for key in [VK_RIGHT, VK_TAB, VK_TAB, VK_SPACE] {
            press(key);
        }
        let time = std::time::Duration::from_secs(2);
        assert_eq!(picks.recv_timeout(time).as_deref(), Ok("translation"));
        press(VK_ESCAPE);
        wait();
        assert!(!panel.alive() && !unsafe { IsWindow(Some(hwnd)).as_bool() });
        assert!(picks.recv().is_err());
    }
}
