//! 設定視窗：左邊是分頁，右邊是一列一列的控制項。有哪些設定由使用的程式決定，
//! 這裡只負責畫出來，並把使用者選了什麼用字串送回去。

use crate::{
    card::from_middle,
    field::{self, Field},
    fonts::{self, Fonts},
    frame::{self, Behind, Content},
    lang::tr,
    painter::{Mark, Painter, Picture, Place, Rect, Sheet, GROUND, INK, WHITE},
    say,
    surface::Surface,
    tactical::{self, block, pill, slant, stripes, Skin, GOLD, SIGNAL},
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

/// 字只有四種大小：標題、分頁、內容、說明
const TITLE: f32 = 22.0;
const TAB: f32 = 15.0;
const BODY: f32 = 14.0;
const NOTE: f32 = 12.0;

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
/// 清單每一列多高、字離邊緣多遠
const ROW: f32 = 50.0;
const INSET: f32 = 12.0;

/// 等使用者按快捷鍵時和等完時送出，這中間全域的快捷鍵要先放開
pub const LISTENING: &str = "listening";
pub const LISTENED: &str = "listened";
/// 快捷鍵那一格多寬
const KEYS: f32 = 230.0;

/// 選到時送出 id。有顏色的畫成色塊，只有動作的項目 on 一律是 false
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub label: String,
    pub id: String,
    pub on: bool,
    pub color: Option<[f32; 3]>,
}

/// 清單裡的一列：上面是名稱，下面是說明
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub title: String,
    pub note: String,
    pub id: String,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Options(Vec<Choice>),
    /// 占滿整個寬度的清單，選到時送出 id
    Rows(Vec<Row>),
    /// 打字的一格。每次改變送出「key=內容」，按 Enter 送出 enter。
    /// value 是一開始的內容，之後換了別的才會蓋掉使用者打的
    Field {
        key: String,
        value: String,
        enter: String,
    },
    /// 快捷鍵。按下去後等使用者按新的組合，送出「key=組合」；關掉時組合是空的
    Keys {
        key: String,
        text: String,
    },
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

    /// 要在上面再開系統的對話框時用
    pub fn hwnd(&self) -> isize {
        self.hwnd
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
    look: Skin,
}

/// 選到的東西用什麼顏色標
fn accent(look: Skin) -> [f32; 3] {
    match look {
        Skin::Tactical => SIGNAL,
        Skin::Soft => GOLD,
        Skin::Glass => WHITE,
    }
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
        if from.get(i) == Some(new) {
            return out;
        }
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

fn arrange(view: &View, tab: usize, listen: Option<Listen>, text: &Rasterizer) -> Result<Page> {
    let look = tactical::skin();
    let (sharp, soft) = (look == Skin::Tactical, look == Skin::Soft);
    let hot = accent(look);
    let mut page = Page {
        look,
        ..Default::default()
    };
    // 戰術介面全部是直角
    // 戰術玻璃比液態玻璃更圓，選項是膠囊
    let round = |r: f32| match look {
        Skin::Tactical => 0.0,
        Skin::Soft => r.max(HIGH / 2.0),
        Skin::Glass => r,
    };
    // 選到的東西旁邊的色條；沒選到也畫一個看不見的，換的時候才會慢慢亮起
    let mark = |to: &mut Vec<Mark>, rect: Rect, on: bool| {
        if sharp {
            to.push(fill(rect, 0.0, SIGNAL, on as u8 as f32));
        }
    };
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
        ..plain(TITLE)
    };
    let left = if look == Skin::Glass { 26.0 } else { 33.0 };
    let rect = Rect::new(left, 10.0, 300.0, HEAD - 14.0);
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
        plain(TITLE),
        (rect, true),
        (WHITE, 0.8),
    )?;
    page.stops.push(Stop {
        rect,
        radius: round(8.0),
        spot: Spot::Close,
    });
    let wide = if sharp { SIDE } else { SIDE - 14.0 };
    let tab_at = |i: usize| Rect::new(14.0, HEAD + i as f32 * 40.0, wide, 34.0);
    // 先畫底色，每一頁的順序才一樣，換頁時會滑過去
    let rect = tab_at(tab);
    if sharp {
        page.frame.push(fill(rect, 0.0, WHITE, 0.95));
        let bar = Rect::new(rect.x, rect.y, 4.0, rect.h);
        page.frame.push(fill(bar, 0.0, SIGNAL, 1.0));
    } else {
        page.frame.push(fill(rect, round(8.0), WHITE, 0.12));
        let bar = Rect::new(rect.x, rect.y + 9.0, 3.0, rect.h - 18.0);
        let bar = match soft {
            true => Rect::new(bar.x + 7.0, bar.y, 3.0, bar.h),
            false => bar,
        };
        page.frame.push(fill(bar, 1.5, hot, 1.0));
    }
    for (i, t) in view.tabs.iter().enumerate() {
        let rect = tab_at(i);
        let on = i == tab;
        let front = if on && sharp { INK } else { WHITE };
        let mut place = Rect::new(rect.x + 14.0, rect.y, rect.w, rect.h);
        if sharp || soft {
            place.x += if soft { 4.0 } else { 0.0 };
            let number = format!("{:02}", i + 1);
            let look = (front, if on { 0.7 } else { 0.4 });
            let style = tactical::style(NOTE);
            word(text, &mut page.frame, &number, style, (place, false), look)?;
            place.x += 22.0;
        }
        let look = (front, if on { 1.0 } else { 0.7 });
        word(
            text,
            &mut page.frame,
            &t.name,
            plain(TAB),
            (place, false),
            look,
        )?;
        page.stops.push(Stop {
            rect,
            radius: round(8.0),
            spot: Spot::Tab(i),
        });
    }

    let mut y = 4.0;
    let items = view.tabs.get(tab).map_or(&[][..], |t| &t.items);
    for (i, item) in items.iter().enumerate() {
        let to = &mut page.marks;
        let label = Style {
            wrap: CONTROL - LEFT - 10.0,
            ..plain(BODY)
        };
        let rect = Rect::new(LEFT, y, label.wrap, HIGH);
        if !item.label.is_empty() {
            if sharp {
                let tick = Rect::new(LEFT - 9.0, y + 10.0, 2.0, HIGH - 20.0);
                to.push(fill(tick, 0.0, WHITE, 0.45));
            }
            word(text, to, &item.label, label, (rect, false), (WHITE, 0.92))?;
        }
        match &item.control {
            Control::Rows(rows) => {
                for (k, row) in rows.iter().enumerate() {
                    if k > 0 {
                        y += ROW + GAP;
                    }
                    let rect = Rect::new(LEFT, y, CONTROL + ROOM - LEFT, ROW);
                    let (back, front) = match row.on {
                        true => ((WHITE, 1.0), INK),
                        false => ((WHITE, 0.09), WHITE),
                    };
                    to.push(fill(rect, round(8.0), back.0, back.1));
                    mark(to, Rect::new(rect.x, y, 4.0, ROW), row.on);
                    for (words, size, top, alpha) in
                        [(&row.title, BODY, 5.0, 0.95), (&row.note, NOTE, 26.0, 0.65)]
                    {
                        if words.is_empty() {
                            continue;
                        }
                        let style = Style {
                            wrap: rect.w - INSET * 2.0,
                            trim: true,
                            ..plain(size)
                        };
                        let place = Rect::new(rect.x + INSET, y + top, style.wrap, 19.0);
                        word(text, to, words, style, (place, false), (front, alpha))?;
                    }
                    page.stops.push(Stop {
                        rect,
                        radius: round(8.0),
                        spot: Spot::Item(i, k),
                    });
                }
                y += if rows.is_empty() { 0.0 } else { ROW } - HIGH;
            }
            // 內容和游標一直在變，在 picture 裡畫
            Control::Field { .. } => {
                let rect = Rect::new(CONTROL, y, ROOM, HIGH);
                to.push(fill(rect, round(8.0), WHITE, 0.09));
                mark(to, Rect::new(rect.x, y + HIGH - 2.0, rect.w, 2.0), true);
                page.stops.push(Stop {
                    rect,
                    radius: round(8.0),
                    spot: Spot::Item(i, 0),
                });
            }
            // 只有說明的一列，不留控制項的高度
            Control::Options(choices) if choices.is_empty() && item.label.is_empty() => y -= HIGH,
            Control::Options(choices) => {
                let mut x = CONTROL;
                for (k, choice) in choices.iter().enumerate() {
                    let w = match choice.color {
                        Some(_) => HIGH,
                        None => text.measure(&choice.label, &plain(BODY))?.0.ceil() + 24.0,
                    };
                    if x > CONTROL && x + w > CONTROL + ROOM {
                        (x, y) = (CONTROL, y + HIGH + GAP);
                    }
                    let rect = Rect::new(x, y, w, HIGH);
                    let radius = round(if choice.color.is_some() {
                        HIGH / 2.0
                    } else {
                        8.0
                    });
                    if let Some(sample) = choice.color {
                        let inner = Rect::new(x + 5.0, y + 5.0, HIGH - 10.0, HIGH - 10.0);
                        to.push(fill(inner, round(inner.w / 2.0), sample, 1.0));
                        let ring = Rect::new(x + 1.0, y + 1.0, HIGH - 2.0, HIGH - 2.0);
                        to.push(Mark::Fill {
                            rect: ring.zoom(if choice.on { 1.0 } else { 0.7 }),
                            radius: round(radius - 1.0),
                            color: hot,
                            alpha: choice.on as u8 as f32,
                            line: 2.0,
                        });
                    } else {
                        let (back, front) = match choice.on {
                            true => ((WHITE, 1.0), (INK, 1.0)),
                            false => ((WHITE, 0.09), (WHITE, 0.9)),
                        };
                        to.push(fill(rect, radius, back.0, back.1));
                        mark(to, Rect::new(x, y + HIGH - 3.0, w, 3.0), choice.on);
                        word(text, to, &choice.label, plain(BODY), (rect, true), front)?;
                    }
                    page.stops.push(Stop {
                        rect,
                        radius,
                        spot: Spot::Item(i, k),
                    });
                    x += w + GAP;
                }
            }
            Control::Keys { text: keys, .. } => {
                let rect = Rect::new(CONTROL, y, KEYS, HIGH);
                let waiting = listen.filter(|l| l.item == i);
                let words = match waiting {
                    Some(Listen { bad: true, .. }) => tr([
                        "要按住 Ctrl、Alt、Shift 其中兩個",
                        "Hold two of Ctrl, Alt, Shift",
                        "Ctrl、Alt、Shift を二つ押す",
                    ]),
                    Some(_) => tr(["請按新的按鍵", "Press new keys", "新しいキーを押す"]),
                    None if keys.is_empty() => tr(["沒有設定", "Not set", "なし"]),
                    None => keys,
                };
                let (back, front) = match waiting {
                    Some(_) => ((WHITE, 1.0), (INK, 1.0)),
                    None if keys.is_empty() => ((WHITE, 0.09), (WHITE, 0.5)),
                    None => ((WHITE, 0.09), (WHITE, 0.9)),
                };
                to.push(fill(rect, round(8.0), back.0, back.1));
                let bar = Rect::new(rect.x, y + HIGH - 3.0, rect.w, 3.0);
                mark(to, bar, waiting.is_some());
                word(text, to, words, plain(BODY), (rect, true), front)?;
                page.stops.push(Stop {
                    rect,
                    radius: round(8.0),
                    spot: Spot::Item(i, 0),
                });
                if !keys.is_empty() {
                    let off = Rect::new(rect.x + rect.w + GAP, y, HIGH, HIGH);
                    word(text, to, "×", plain(TAB), (off, true), (WHITE, 0.7))?;
                    page.stops.push(Stop {
                        rect: off,
                        radius: round(8.0),
                        spot: Spot::Item(i, 1),
                    });
                }
            }
            Control::Switch { on, .. } => {
                let rect = Rect::new(CONTROL, y + 3.0, 44.0, 24.0);
                let (back, knob, x) = match on {
                    true => ((hot, 1.0), INK, rect.x + 23.0),
                    false => ((WHITE, 0.2), WHITE, rect.x + 3.0),
                };
                to.push(fill(rect, round(12.0), back.0, back.1));
                let knob_at = Rect::new(x, rect.y + 3.0, 18.0, 18.0);
                to.push(fill(knob_at, round(9.0), knob, 0.95));
                page.stops.push(Stop {
                    rect,
                    radius: round(12.0),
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
                    to.push(fill(sung, 2.0, hot, 1.0));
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
                let mut knob = Rect::new(knob, y + (HIGH - KNOB) / 2.0, KNOB, KNOB);
                if sharp {
                    // 刻度在軌道下面，把手是細長的方塊
                    for k in 0..=10 {
                        let x = rect.x + KNOB / 2.0 + (rect.w - KNOB) * k as f32 / 10.0;
                        let tick = Rect::new(x - 0.5, y + HIGH - 7.0, 1.0, 4.0);
                        to.push(fill(tick, 0.0, WHITE, 0.3));
                    }
                    knob = Rect::new(knob.x + 4.0, knob.y - 1.0, 8.0, KNOB + 2.0);
                }
                to.push(fill(knob, round(KNOB / 2.0), WHITE, 1.0));
                let place = Rect::new(rect.x + rect.w + 12.0, y, VALUE, HIGH);
                let look = (WHITE, 0.8);
                word(text, to, value_text, plain(BODY), (place, false), look)?;
                page.stops.push(Stop {
                    rect,
                    radius: round(8.0),
                    spot: Spot::Item(i, 0),
                });
            }
        }
        y += HIGH;
        if !item.note.is_empty() {
            let style = Style {
                wrap: ROOM,
                ..plain(NOTE)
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

/// 哪一項在等快捷鍵；bad 是剛才按的不能用
#[derive(Clone, Copy, Debug, PartialEq)]
struct Listen {
    item: usize,
    bad: bool,
}

/// 按鍵的名稱，和 global-hotkey 認得的一樣。單獨的 Ctrl 等等和不適合的回傳 None
pub fn key_name(code: u16) -> Option<String> {
    let one = |c: char| Some(c.to_string());
    match VIRTUAL_KEY(code) {
        VK_OEM_PLUS => one('='),
        VK_OEM_MINUS => one('-'),
        VK_OEM_COMMA => one(','),
        VK_OEM_PERIOD => one('.'),
        VK_OEM_1 => one(';'),
        VK_OEM_2 => one('/'),
        VK_OEM_3 => one('`'),
        VK_OEM_4 => one('['),
        VK_OEM_5 => one('\\'),
        VK_OEM_6 => one(']'),
        VK_OEM_7 => one('\''),
        VK_SPACE => Some("Space".into()),
        VK_UP => Some("Up".into()),
        VK_DOWN => Some("Down".into()),
        VK_LEFT => Some("Left".into()),
        VK_RIGHT => Some("Right".into()),
        VK_HOME => Some("Home".into()),
        VK_END => Some("End".into()),
        VK_PRIOR => Some("PageUp".into()),
        VK_NEXT => Some("PageDown".into()),
        VK_INSERT => Some("Insert".into()),
        VIRTUAL_KEY(n @ (0x30..=0x39 | 0x41..=0x5a)) => one(n as u8 as char),
        VIRTUAL_KEY(n @ 0x60..=0x69) => Some(format!("Num{}", n - 0x60)),
        VIRTUAL_KEY(n @ 0x70..=0x87) => Some(format!("F{}", n - 0x6f)),
        _ => None,
    }
}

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
    /// 打字的格子，換分頁時內容還在
    fields: Vec<Field>,
    listen: Option<Listen>,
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
        let mut desk = Self {
            page: arrange(&view, 0, None, text)?,
            view: View::default(),
            tab: 0,
            high,
            scroll: Tween::default(),
            down: None,
            focus: None,
            fields: Vec::new(),
            listen: None,
            sent: String::new(),
            old: Default::default(),
            change: Tween::at(1.0),
            turned: 0.0,
            lit: Vec::new(),
            ring: Default::default(),
        };
        desk.fill_fields(&view, text)?;
        desk.view = view;
        Ok(desk)
    }

    /// 內容換了的格子重新填，其他的保留使用者打的
    fn fill_fields(&mut self, view: &View, text: &Rasterizer) -> Result<()> {
        for item in view.tabs.iter().flat_map(|t| &t.items) {
            let Control::Field { key, value, .. } = &item.control else {
                continue;
            };
            let old = self.fields.iter_mut().find(|f| f.key == *key);
            if old.as_ref().is_some_and(|f| f.seed == *value) {
                continue;
            }
            let mut new = Field::new(key, value);
            new.fit(text, ROOM - INSET * 2.0)?;
            match old {
                Some(old) => *old = new,
                None => self.fields.push(new),
            }
        }
        Ok(())
    }

    /// 某一項的格子
    fn field(&mut self, item: usize) -> Option<&mut Field> {
        let Some(Control::Field { key, .. }) = self.control(item) else {
            return None;
        };
        let key = key.clone();
        self.fields.iter_mut().find(|f| f.key == key)
    }

    /// 正在打字的格子
    fn typing(&mut self) -> Option<&mut Field> {
        match self.focus {
            Some(Spot::Item(i, _)) => self.field(i),
            _ => None,
        }
    }

    /// 改正在打字的格子；內容變了就回傳要送出的
    fn edit(
        &mut self,
        text: &Rasterizer,
        change: impl FnOnce(&mut Field) -> Result<()>,
    ) -> Result<Option<String>> {
        let Some(field) = self.typing() else {
            return Ok(None);
        };
        let old = field.text.clone();
        change(field)?;
        field.fit(text, ROOM - INSET * 2.0)?;
        Ok((field.text != old).then(|| format!("{}={}", field.key, field.text)))
    }

    /// 滑鼠按下去：格子要馬上可以打字，其他的不顯示鍵盤的框線
    fn press(&mut self, spot: Option<Spot>, x: f32, text: &Rasterizer) -> Result<()> {
        self.focus = None;
        let Some(spot @ Spot::Item(i, _)) = spot else {
            return Ok(());
        };
        let left = self.stop(spot).map_or(0.0, |s| s.rect.x) + INSET;
        if self.field(i).is_some() {
            self.focus = Some(spot);
            self.edit(text, |f| f.point(x - left, text))?;
        }
        Ok(())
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
        self.page = arrange(&view, self.tab, self.listen, text)?;
        self.fill_fields(&view, text)?;
        self.view = view;
        // 清單變短時不要停在空白的地方
        self.scroll_to(self.scroll.get(now + 1.0), now, 0.18);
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
        self.listen = None;
        self.page = arrange(&self.view, tab, None, text)?;
        Ok(())
    }

    /// 開始或不再等快捷鍵，畫面跟著換
    fn hear(&mut self, listen: Option<Listen>, text: &Rasterizer, now: f64) -> Result<()> {
        if self.listen != listen {
            self.animate(now, 0.0, 0.2);
            self.listen = listen;
            self.page = arrange(&self.view, self.tab, listen, text)?;
        }
        Ok(())
    }

    /// 等快捷鍵時按了一個鍵，held 是 Ctrl、Alt、Shift 有沒有按著。回傳要送出的
    fn heard(
        &mut self,
        code: u16,
        held: [bool; 3],
        text: &Rasterizer,
        now: f64,
    ) -> Result<Vec<String>> {
        let Some(Listen { item, .. }) = self.listen else {
            return Ok(Vec::new());
        };
        let Some(Control::Keys { key, .. }) = self.control(item) else {
            self.hear(None, text, now)?;
            return Ok(vec![LISTENED.into()]);
        };
        let key = key.clone();
        let count = held.iter().filter(|h| **h).count();
        let new = match VIRTUAL_KEY(code) {
            // 先按住 Ctrl 之類的，還沒按完
            VK_CONTROL | VK_MENU | VK_SHIFT | VK_LCONTROL | VK_RCONTROL | VK_LMENU | VK_RMENU
            | VK_LSHIFT | VK_RSHIFT => return Ok(Vec::new()),
            VK_ESCAPE => None,
            VK_BACK | VK_DELETE if count == 0 => Some(String::new()),
            // 只有一個的話，複製、貼上之類的會在所有程式裡失效
            _ => match key_name(code).filter(|_| count >= 2) {
                Some(name) => {
                    let names = ["Ctrl+", "Alt+", "Shift+"];
                    let held = names.iter().zip(held).filter(|n| n.1).map(|n| *n.0);
                    Some(held.collect::<String>() + &name)
                }
                None => {
                    self.hear(Some(Listen { item, bad: true }), text, now)?;
                    return Ok(Vec::new());
                }
            },
        };
        self.hear(None, text, now)?;
        let new = new.map(|new| format!("{key}={new}"));
        Ok(new.into_iter().chain([LISTENED.into()]).collect())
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
                Some(Control::Rows(rows)) => rows.get(k).map(|r| r.id.clone()),
                Some(Control::Switch { id, .. }) => Some(id.clone()),
                Some(Control::Keys { key, .. }) if k == 1 => Some(format!("{key}=")),
                Some(Control::Keys { .. }) => {
                    let listen = Listen {
                        item: i,
                        bad: false,
                    };
                    self.hear(Some(listen), text, now)?;
                    Some(LISTENING.into())
                }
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
                // 沒有東西可以選的項目跳過
                if self.focus.is_some_and(|f| self.stop(f).is_none()) {
                    return self.key(key, text, now);
                }
                self.edit(text, |f| {
                    f.select_all();
                    Ok(())
                })?;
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
            (Key::Enter, Spot::Item(i, _)) if self.field(i).is_some() => {
                if let Some(Control::Field { enter, .. }) = self.control(i) {
                    out = Some(enter.clone());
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

    /// 這個位置是格子的話，它的內容和是不是正在打字
    fn typed(&self, spot: Spot) -> Option<(&Field, bool)> {
        let Spot::Item(i, _) = spot else { return None };
        let Some(Control::Field { key, .. }) = self.control(i) else {
            return None;
        };
        let field = self.fields.iter().find(|f| f.key == *key)?;
        Some((field, self.focus == Some(spot)))
    }

    /// 游標在視窗裡的位置，給輸入法用
    fn caret(&self, now: f64) -> Option<(f32, f32)> {
        let spot = self.focus?;
        let (field, _) = self.typed(spot)?;
        let rect = self.place(self.stop(spot)?, now);
        Some((rect.x + INSET + field.caret, rect.y + 5.0))
    }

    /// 戰術玻璃：標題左邊的黃色短條和頁碼
    fn label(&self) -> Vec<Mark> {
        let (at, of) = (self.tab + 1, self.view.tabs.len());
        let page = format!("{at:02} / {of:02}");
        vec![
            pill(Rect::new(22.0, 25.0, 4.0, 20.0), 2.0, GOLD, 1.0),
            tactical::word(page, NOTE, (WIDTH - 102.0, 24.0), WHITE, 0.6),
        ]
    }

    /// 戰術介面的底：標題下的線、頁碼和左下角的大編號
    fn plate(&self, now: f64) -> Vec<Mark> {
        let mut marks = tactical::plate(WIDTH, self.high);
        let (left, right) = (14.0, WIDTH - 14.0);
        marks.push(slant(left - 2.0, 24.0, 4.0, 22.0, SIGNAL, 1.0));
        let line = HEAD - 7.0;
        marks.push(block(left, line, right - left, 1.0, WHITE, 0.22));
        marks.push(block(left, line - 1.0, SIDE, 3.0, WHITE, 0.8));
        let band = Rect::new(right - 60.0, line - 3.0, 60.0, 6.0);
        stripes(&mut marks, band, WHITE, 0.55);
        // 分頁和內容中間的刻度
        let (top, long) = (HEAD + 4.0, self.high - HEAD - FOOT - 8.0);
        let count = (long / 12.0) as usize;
        marks.extend((0..=count).map(|i| {
            let wide = if i % 5 == 0 { 5.0 } else { 2.0 };
            block(SIDE + 17.0, top + i as f32 * 12.0, wide, 1.0, WHITE, 0.25)
        }));
        let (at, of) = (self.tab + 1, self.view.tabs.len());
        let page = format!("{at:02} / {of:02}");
        marks.push(tactical::word(
            page,
            NOTE,
            (WIDTH - 102.0, 24.0),
            WHITE,
            0.6,
        ));
        // 換頁時新的編號慢慢出現
        let k = match self.turned == 0.0 {
            true => 1.0,
            false => self.change.get(now),
        };
        let spot = (left, self.high - 134.0);
        let number = format!("{at:02}");
        marks.push(tactical::word(number, 92.0, spot, WHITE, 0.09 * k));
        marks
    }

    fn picture(
        &mut self,
        size: (u32, u32),
        scale: f32,
        over: Option<Spot>,
        card: f32,
        now: f64,
    ) -> Picture {
        let look = self.page.look;
        let sharp = look == Skin::Tactical;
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
                Spot::Item(i, _) => matches!(
                    self.control(i),
                    Some(Control::Slider { .. } | Control::Field { .. })
                ),
                _ => false,
            };
            if let Some((field, on)) = self.typed(stop.spot) {
                let k = match self.turned == 0.0 {
                    true => 1.0,
                    false => self.change.get(now),
                };
                write(to, field, rect, (on, k), now);
            }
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
                radius: if sharp { 0.0 } else { radius + 2.0 },
                color: accent(look),
                alpha,
                line: 1.5,
            });
        }
        if self.page.high > body.h {
            let h = body.h * body.h / self.page.high;
            let y = body.y + shift / self.page.high * body.h;
            let thumb = Rect::new(WIDTH - 10.0, y, 4.0, h);
            marks.push(fill(thumb, if sharp { 0.0 } else { 2.0 }, WHITE, 0.25));
        }
        let mut back = match look {
            Skin::Tactical => self.plate(now),
            Skin::Soft => self.label(),
            Skin::Glass => Vec::new(),
        };
        back.append(&mut frame);
        frame = back;
        let sheet = |clip, marks| Sheet {
            clip,
            opacity: 1.0,
            marks,
            ..Default::default()
        };
        Picture {
            size,
            scale,
            color: WHITE,
            slab: look == Skin::Glass,
            frost: (look == Skin::Soft) as u8 as f32,
            veil: tactical::VEIL,
            sharp,
            ground: if sharp { tactical::GROUND } else { GROUND },
            panel: 0.98,
            radius: tactical::radius(),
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

/// 把 WM_CHAR 送來的拼成完整的字；half 是先到的那一半
fn whole(half: &mut Option<u16>, unit: u16) -> Option<String> {
    // 退格、Tab 和 Ctrl 組合鍵也會送來，而且可能插在兩半中間
    if char::from_u32(unit as u32).is_some_and(char::is_control) {
        return None;
    }
    if (0xd800..0xdc00).contains(&unit) {
        *half = Some(unit);
        return None;
    }
    let units: Vec<u16> = half.take().into_iter().chain([unit]).collect();
    // 只剩後半的話拼不出字，不要留下「�」
    String::from_utf16(&units).ok()
}

/// 畫格子裡的字、全選的底色和一閃一閃的游標
fn write(to: &mut Vec<Mark>, field: &Field, rect: Rect, (on, k): (bool, f32), now: f64) {
    let left = rect.x + INSET;
    if on && field.all {
        let back = Rect::new(left - 2.0, rect.y + 5.0, field.caret + 4.0, rect.h - 10.0);
        to.push(fill(back, 3.0, WHITE, 0.28 * k));
    }
    if !field.shown.is_empty() {
        let style = field::style();
        to.push(Mark::Word {
            at: (left, rect.y + (rect.h - style.size * style.leading) / 2.0),
            text: field.shown.clone(),
            style,
            color: WHITE,
            alpha: 0.95 * k,
        });
    }
    if on && !field.all && now.rem_euclid(1.06) < 0.6 {
        let line = Rect::new(left + field.caret, rect.y + 7.0, 1.5, rect.h - 14.0);
        to.push(fill(line, 0.0, WHITE, k));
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
    /// 輸入法開著，以及上次放在哪裡
    ime: Option<(i32, i32)>,
    /// 一個字分成兩半送來時，先到的那一半
    half: Option<u16>,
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
            behind: {
                field::allow_ime(hwnd, false);
                Behind::new(hwnd)
            },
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
            ime: None,
            half: None,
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

    /// 不等快捷鍵了；回傳剛才等的是哪一項
    fn deafen(&mut self) -> Option<usize> {
        let item = self.desk.listen?.item;
        if let Err(e) = self.desk.hear(None, &self.painter.text, self.now()) {
            eprintln!("設定視窗畫不出快捷鍵：{e}");
        }
        self.send(Some(LISTENED.into()));
        Some(item)
    }

    fn leave(&mut self) {
        self.leaving = true;
        self.card.go(0.0, self.now(), 0.18);
    }

    /// 正在打字時的按鍵；回傳 false 代表和平常一樣處理
    fn type_key(&mut self, code: VIRTUAL_KEY) -> Result<bool> {
        let control = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let pasted = match code {
            VK_V if control => field::clipboard(self.hwnd),
            _ => None,
        };
        let id = self.desk.edit(&self.painter.text, |f| {
            match code {
                VK_LEFT => f.step(-1),
                VK_RIGHT => f.step(1),
                VK_HOME => f.end(false),
                VK_END => f.end(true),
                VK_BACK => f.erase(true),
                VK_DELETE => f.erase(false),
                VK_A if control => f.select_all(),
                _ => {
                    if let Some(words) = &pasted {
                        f.insert(words);
                    }
                }
            }
            Ok(())
        })?;
        self.send(id);
        // 這幾個鍵和平常一樣，其他的留給 WM_CHAR
        Ok(![VK_ESCAPE, VK_TAB, VK_RETURN, VK_UP, VK_DOWN].contains(&code))
    }

    fn type_char(&mut self, unit: u16) -> Result<()> {
        let Some(words) = whole(&mut self.half, unit) else {
            return Ok(());
        };
        let id = self.desk.edit(&self.painter.text, |f| {
            f.insert(&words);
            Ok(())
        })?;
        self.send(id);
        Ok(())
    }

    /// 輸入法只在打字時開，選字的視窗跟著游標
    fn follow_ime(&mut self, now: f64) {
        let at = self.desk.caret(now).map(|(x, y)| {
            let px = |v: f32| (v * self.scale).round() as i32;
            (px(x), px(y))
        });
        if at == self.ime {
            return;
        }
        if at.is_some() != self.ime.is_some() {
            field::allow_ime(self.hwnd, at.is_some());
        }
        if let Some(at) = at {
            field::place_ime(self.hwnd, at);
        }
        self.ime = at;
    }

    fn key(&mut self, code: u16) -> Result<()> {
        if self.desk.listen.is_some() {
            let held = [VK_CONTROL, VK_MENU, VK_SHIFT];
            let held = held.map(|k| unsafe { GetKeyState(k.0 as i32) } < 0);
            let now = self.now();
            for id in self.desk.heard(code, held, &self.painter.text, now)? {
                self.send(Some(id));
            }
            return Ok(());
        }
        let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        if self.desk.typing().is_some() && self.type_key(VIRTUAL_KEY(code))? {
            return Ok(());
        }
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
        // 樣子也可能在設定裡換了
        if next != self.desk.view || tactical::skin() != self.desk.page.look {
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
        self.follow_ime(now);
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
                    Some(spot) if self.desk.typed(spot).is_some() => IDC_IBEAM,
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
                self.desk.sent.clear();
                let waited = self.deafen();
                // 再按一次同一格就只是取消
                self.desk.down = self
                    .desk
                    .spot_at(at, now)
                    .filter(|s| waited.is_none_or(|item| *s != Spot::Item(item, 0)));
                if let Err(e) = self.desk.press(self.desk.down, at.0, &self.painter.text) {
                    eprintln!("設定視窗的游標放不進去：{e}");
                }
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
            // 等快捷鍵時，按住不放送來的重複按鍵不算
            WM_KEYDOWN if self.desk.listen.is_some() && l.0 & (1 << 30) != 0 => {}
            // 含 Alt 的組合走這裡，不處理的話會打開系統選單
            WM_SYSKEYDOWN if self.desk.listen.is_some() => {
                if let Err(e) = self.key(w.0 as u16) {
                    eprintln!("設定視窗記不了快捷鍵：{e}");
                }
            }
            // 剛按完的組合會再送來一次，交給系統會發出提示音。空白鍵是系統選單
            WM_SYSCHAR if w.0 != 0x20 => {}
            WM_KILLFOCUS => {
                self.deafen();
                return None;
            }
            WM_KEYDOWN => {
                if let Err(e) = self.key(w.0 as u16) {
                    eprintln!("設定視窗換頁失敗：{e}");
                }
            }
            WM_CHAR => {
                if let Err(e) = self.type_char(w.0 as u16) {
                    eprintln!("設定視窗打不了字：{e}");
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
    fn typing_into_a_field_and_picking_from_a_list() {
        let bench = Bench::new();
        let text = &bench.painter.text;
        let view = |value: &str, rows: usize| View {
            title: "找".into(),
            tabs: vec![Tab {
                name: "搜尋".into(),
                items: vec![
                    item(
                        "歌名",
                        Control::Field {
                            key: "title".into(),
                            value: value.into(),
                            enter: "search".into(),
                        },
                    ),
                    item("", Control::Options(vec![])),
                    item(
                        "",
                        Control::Rows(
                            (0..rows)
                                .map(|i| Row {
                                    title: format!("第 {i} 首"),
                                    note: "很長的說明".repeat(30),
                                    id: format!("pick={i}"),
                                    on: i == 0,
                                })
                                .collect(),
                        ),
                    ),
                ],
            }],
        };
        let mut desk = Desk::new(view("舊歌", 0), HEIGHT, text).unwrap();
        let spot = Spot::Item(0, 0);
        let rect = desk.stop(spot).unwrap().rect;
        // 沒有點格子時打的字不算
        let add = |desk: &mut Desk, words: &str| {
            desk.edit(text, |f| {
                f.insert(words);
                Ok(())
            })
            .unwrap()
        };
        assert_eq!(add(&mut desk, "x"), None);
        desk.press(Some(spot), rect.x + 300.0, text).unwrap();
        assert_eq!(add(&mut desk, "=1").as_deref(), Some("title=舊歌=1"));
        assert!(desk.caret(0.0).unwrap().0 > rect.x + INSET);
        // 搜尋結果出來時，打到一半的字還在
        desk.set(view("舊歌", 20), text, 1.0).unwrap();
        assert_eq!(desk.typing().unwrap().text, "舊歌=1");
        let enter = desk.key(Key::Enter, text, 2.0).unwrap();
        assert_eq!(enter.as_deref(), Some("search"));
        // 沒有選項的那一項會跳過
        desk.key(Key::Next(1), text, 3.0).unwrap();
        assert_eq!(desk.focus, Some(Spot::Item(2, 0)));
        for i in 1..20 {
            desk.key(Key::Move(1), text, 3.0 + i as f64).unwrap();
        }
        let picked = desk.key(Key::Enter, text, 30.0).unwrap();
        assert_eq!(picked.as_deref(), Some("pick=19"));
        let last = desk.place(desk.stop(Spot::Item(2, 19)).unwrap(), 31.0);
        assert!(last.y + last.h <= desk.body().y + desk.body().h);
        // 換歌：重新填，清單沒了就捲回去
        desk.set(view("新歌", 0), text, 40.0).unwrap();
        assert_eq!((desk.fields[0].text.as_str(), desk.focus), ("新歌", None));
        assert_eq!(desk.scroll.get(41.0), 0.0);
        // 按別的地方就不打了
        desk.press(Some(spot), rect.x, text).unwrap();
        assert!(desk.typing().is_some());
        desk.press(None, 0.0, text).unwrap();
        assert!(desk.typing().is_none() && desk.caret(42.0).is_none());
    }

    #[test]
    fn a_shortcut_is_recorded_only_with_two_modifiers() {
        let bench = Bench::new();
        let text = &bench.painter.text;
        let keys = Control::Keys {
            key: "hotkey:lock".into(),
            text: "Ctrl+Alt+L".into(),
        };
        let view = View {
            title: "設定".into(),
            tabs: vec![Tab {
                name: "快捷鍵".into(),
                items: vec![item("鎖定", keys)],
            }],
        };
        let mut desk = Desk::new(view, HEIGHT, text).unwrap();
        let spot = Spot::Item(0, 0);
        let (none, one, two) = ([false; 3], [true, false, false], [true, false, true]);
        let code = |c: char| c as u16;
        let begin = |desk: &mut Desk| {
            let id = desk.act(spot, text, 1.0).unwrap();
            assert_eq!(id.as_deref(), Some(LISTENING));
        };
        begin(&mut desk);
        // 按住 Ctrl、只有 Ctrl 的組合，都還在等
        for (key, held) in [(VK_CONTROL.0, one), (code('C'), one), (code('C'), none)] {
            assert!(desk.heard(key, held, text, 2.0).unwrap().is_empty());
            assert!(desk.listen.is_some());
        }
        assert!(desk.listen.unwrap().bad);
        let sent = desk.heard(VK_OEM_PLUS.0, two, text, 3.0).unwrap();
        assert_eq!(sent, ["hotkey:lock=Ctrl+Shift+=", LISTENED]);
        assert!(desk.listen.is_none());
        // Esc 不改，退格是關掉
        begin(&mut desk);
        assert_eq!(
            desk.heard(VK_ESCAPE.0, none, text, 4.0).unwrap(),
            [LISTENED]
        );
        begin(&mut desk);
        let sent = desk.heard(VK_BACK.0, none, text, 5.0).unwrap();
        assert_eq!(sent, ["hotkey:lock=", LISTENED]);
        // 旁邊的 × 也是關掉
        let sent = desk.act(Spot::Item(0, 1), text, 6.0).unwrap();
        assert_eq!(sent.as_deref(), Some("hotkey:lock="));
    }

    #[test]
    fn characters_sent_in_halves_are_joined() {
        let mut half = None;
        let mut feed = |units: &[u16]| -> String {
            units.iter().filter_map(|u| whole(&mut half, *u)).collect()
        };
        let [first, second] = [0xd83d, 0xde00]; // 😀
        assert_eq!(feed(&[first, second]), "😀");
        assert_eq!(feed(&[first, 9, second, 8, 13]), "😀");
        assert_eq!(feed(&[second]), "");
        assert_eq!(feed(&[0x6b4c, 0x20]), "歌 ");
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
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        use windows::Win32::UI::HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            // 主程式一直有別的執行緒用著 COM；這裡沒有的話，視窗的執行緒一結束 COM 就整個關掉
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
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

    /// 同上，會跳出視窗：真的按下組合鍵，含 Alt 的走另一種訊息
    #[test]
    #[ignore]
    fn real_shortcut() {
        let fonts = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fonts").into();
        let keys = Control::Keys {
            key: "hotkey:lock".into(),
            text: String::new(),
        };
        let view = View {
            title: "設定".into(),
            tabs: vec![Tab {
                name: "快捷鍵".into(),
                items: vec![item("鎖定", keys)],
            }],
        };
        let (panel, picks) = Panel::open(fonts, view).unwrap();
        let hwnd = HWND(panel.hwnd as _);
        let wait = || std::thread::sleep(std::time::Duration::from_millis(500));
        let post = |key: VIRTUAL_KEY| unsafe {
            PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(0)).unwrap()
        };
        wait();
        panel.front();
        wait();
        post(VK_TAB);
        post(VK_TAB);
        let time = std::time::Duration::from_secs(2);
        for (held, expected) in [
            ([VK_CONTROL, VK_MENU], "hotkey:lock=Ctrl+Alt+F9"),
            ([VK_MENU, VK_SHIFT], "hotkey:lock=Alt+Shift+F9"),
        ] {
            post(VK_RETURN);
            assert_eq!(picks.recv_timeout(time).as_deref(), Ok(LISTENING));
            // 沒有在最前面的話，按鍵會送到使用者正在用的程式
            assert_eq!(unsafe { GetForegroundWindow() }, hwnd, "視窗不在最前面");
            let key = |key: VIRTUAL_KEY, up: bool| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        dwFlags: if up {
                            KEYEVENTF_KEYUP
                        } else {
                            Default::default()
                        },
                        ..Default::default()
                    },
                },
            };
            let [a, b] = held;
            let inputs = [
                key(a, false),
                key(b, false),
                key(VK_F9, false),
                key(VK_F9, true),
                key(b, true),
                key(a, true),
            ];
            unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
            assert_eq!(picks.recv_timeout(time).as_deref(), Ok(expected));
            assert_eq!(picks.recv_timeout(time).as_deref(), Ok(LISTENED));
        }
        post(VK_ESCAPE);
        wait();
        assert!(!panel.alive());
    }

    /// 同上，會跳出視窗：真的打字進去，也試試分成兩半送來的字
    #[test]
    #[ignore]
    fn real_typing() {
        let fonts = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fonts").into();
        let field = Control::Field {
            key: "title".into(),
            value: "歌".into(),
            enter: "search".into(),
        };
        let view = View {
            title: "找".into(),
            tabs: vec![Tab {
                name: "搜尋".into(),
                items: vec![item("歌名", field)],
            }],
        };
        let (panel, picks) = Panel::open(fonts, view).unwrap();
        let hwnd = HWND(panel.hwnd as _);
        let post =
            |msg, w: usize| unsafe { PostMessageW(Some(hwnd), msg, WPARAM(w), LPARAM(0)).unwrap() };
        std::thread::sleep(std::time::Duration::from_millis(500));
        // 第一次 Tab 停在分頁，第二次才到格子，內容全選
        for key in [VK_TAB, VK_TAB, VK_END] {
            post(WM_KEYDOWN, key.0 as usize);
        }
        for unit in "曲😀".encode_utf16() {
            post(WM_CHAR, unit as usize);
        }
        post(WM_KEYDOWN, VK_BACK.0 as usize);
        post(WM_KEYDOWN, VK_RETURN.0 as usize);
        let time = std::time::Duration::from_secs(2);
        for expected in ["title=歌曲", "title=歌曲😀", "title=歌曲", "search"] {
            assert_eq!(picks.recv_timeout(time).as_deref(), Ok(expected));
        }
        post(WM_KEYDOWN, VK_ESCAPE.0 as usize);
        assert!(picks.recv_timeout(time).is_err());
    }
}
