//! 訊息卡片：更新和安裝時跳出的小視窗。標題像歌詞一樣，跟著進度逐字亮起。

use crate::{
    fonts::{self, Fonts},
    frame::{self, Behind, Content},
    glass::Paint,
    painter::{
        label_style, Bar, Button, Label, Painter, Picture, Place, Rect, Sheet, Text, GROUND, WHITE,
    },
    surface::Surface,
    tactical::{self, pill, stripes, word, Skin, GOLD, SIGNAL},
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
        Graphics::Gdi::{MonitorFromPoint, ScreenToClient, MONITOR_DEFAULTTOPRIMARY},
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE, VK_RETURN},
            WindowsAndMessaging::*,
        },
    },
};

/// 按 Esc 或 Alt+F4，以及卡片自己出問題時的回答
pub const CLOSE: &str = "close";
const LEAVE: u32 = WM_APP + 1;
const WIDTH: f32 = 420.0;
const PAD: f32 = 30.0;
const BAR: f32 = 60.0;
/// 內容太長時只留這麼高，下緣淡出
const TALLEST: f32 = 320.0;

/// 卡片的內容
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub title: String,
    /// 標題下方的小字
    pub note: String,
    /// 條列的內容
    pub lines: Vec<String>,
    /// 標題亮到哪裡，0 到 1；None 代表出現時從頭亮到尾
    pub progress: Option<f32>,
    /// 按下時的回答和按鈕上的字。最後一個是主要按鈕，按 Enter 也可以；
    /// 有進度時沒有主要按鈕，免得不小心取消
    pub buttons: Vec<(&'static str, &'static str)>,
    /// 標題放大置中，安裝時用。最後一個按鈕以外的是選項，放在它上面一排
    pub hero: bool,
    /// 目前選的是哪個選項
    pub chosen: Option<&'static str>,
}

impl View {
    /// 除了進度和小字之外都一樣，就不用換頁
    fn same_page(&self, other: &Self) -> bool {
        (&self.title, &self.lines, &self.buttons, self.hero)
            == (&other.title, &other.lines, &other.buttons, other.hero)
            && self.chosen == other.chosen
    }
}

/// 卡片的外觀
pub struct Look {
    pub fonts: PathBuf,
    /// 顯示在工作列，並且一開始就取得焦點
    pub main: bool,
}

pub struct Card {
    hwnd: isize,
    view: Arc<Mutex<View>>,
    clicks: mpsc::Receiver<&'static str>,
    thread: Option<JoinHandle<()>>,
}

impl Card {
    pub fn open(look: Look, view: View) -> Result<Self> {
        let view = Arc::new(Mutex::new(view));
        let (shared, (clicked, clicks)) = (view.clone(), mpsc::channel());
        let main = look.main;
        let (hwnd, thread) = frame::open("card", main, main, move |hwnd| {
            State::new(hwnd, look, shared, clicked)
        })?;
        Ok(Self {
            hwnd,
            view,
            clicks,
            thread: Some(thread),
        })
    }

    pub fn show(&self, view: View) {
        *self.view.lock().unwrap_or_else(|e| e.into_inner()) = view;
    }

    /// 等使用者按下按鈕
    pub fn wait(&self) -> &'static str {
        self.clicks.recv().unwrap_or(CLOSE)
    }

    /// 上次看過之後有沒有按下按鈕
    pub fn pressed(&self) -> Option<&'static str> {
        match self.clicks.try_recv() {
            Ok(answer) => Some(answer),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(CLOSE),
        }
    }
}

impl Drop for Card {
    /// 淡出後才回來
    fn drop(&mut self) {
        let hwnd = HWND(self.hwnd as _);
        let sent = unsafe { PostMessageW(Some(hwnd), LEAVE, WPARAM(0), LPARAM(0)) };
        if let (Ok(()), Some(thread)) = (sent, self.thread.take()) {
            let _ = thread.join();
        }
    }
}

// ---------- 排版 ----------

/// 排好的一頁。位置是縮放前的單位
struct Page {
    size: (f32, f32),
    title: (Style, (f32, f32)),
    note: (Style, (f32, f32)),
    lines: Vec<(String, Style, (f32, f32))>,
    /// 條列內容的下緣
    end: f32,
    bar: Rect,
    buttons: Vec<Rect>,
}

fn plain(size: f32, wrap: f32, center: bool, scale: f32) -> Style {
    Style {
        face: fonts::plain(),
        size: size * scale,
        vertical: false,
        wrap: wrap * scale,
        spacing: 0.0,
        leading: 1.55,
        center,
        trim: false,
    }
}

fn arrange(view: &View, text: &Rasterizer, scale: f32) -> Result<Page> {
    let room = WIDTH - PAD * 2.0;
    let measure = |words: &str, style: &Style| -> Result<(f32, f32)> {
        let (w, h) = text.measure(words, style)?;
        Ok((w / scale, h / scale))
    };
    let left = |w: f32| match view.hero {
        true => (WIDTH - w) / 2.0,
        false => PAD,
    };
    let style = Style {
        face: fonts::title(),
        size: if view.hero { 46.0 } else { 27.0 } * scale,
        spacing: if view.hero { 0.08 } else { 0.02 },
        leading: 1.3,
        ..plain(0.0, room, view.hero, scale)
    };
    let mut y = if view.hero { 46.0 } else { 24.0 };
    let (w, h) = measure(&view.title, &style)?;
    let title = (style, (left(w), y));
    y += h + if view.hero { 10.0 } else { 4.0 };

    // 小字會隨下載進度改變，高度固定一行以上，卡片才不會跳動
    let style = plain(14.0, room, view.hero, scale);
    let (w, h) = measure(
        if view.note.is_empty() {
            " "
        } else {
            &view.note
        },
        &style,
    )?;
    let note = (style, (left(w), y));
    y += h;

    let mut lines = Vec::new();
    let end = y + TALLEST;
    if !view.lines.is_empty() {
        y += 14.0;
    }
    for line in &view.lines {
        let dot = plain(14.0, room, false, scale);
        let style = plain(14.0, room - 18.0, false, scale);
        let high = measure(line, &style)?.1;
        lines.push(("・".into(), dot, (PAD - 4.0, y)));
        lines.push((line.clone(), style, (PAD + 14.0, y)));
        y += high + 6.0;
    }
    let end = y.min(end);
    y = end + if view.hero { 30.0 } else { 18.0 };

    let bar = Rect::new(PAD - 14.0, y, room + 28.0, BAR);
    let mut buttons = Vec::new();
    for (_, label) in &view.buttons {
        let w = measure(label, &label_style(f32::MAX))?.0;
        buttons.push(Rect::new(0.0, y + 13.0, (w + 34.0).max(76.0), 34.0));
    }
    let line = |buttons: &mut [Rect]| {
        let total: f32 = buttons.iter().map(|b| b.w + 8.0).sum::<f32>() - 8.0;
        let mut x = if view.hero {
            (WIDTH - total) / 2.0
        } else {
            WIDTH - PAD - total
        };
        for b in buttons {
            b.x = x;
            x += b.w + 8.0;
        }
    };
    let mut row = 0.0;
    if view.hero && buttons.len() > 1 {
        let last = buttons.len() - 1;
        let (options, main) = buttons.split_at_mut(last);
        line(options);
        line(main);
        row = 50.0;
        main[0].y += row;
    } else {
        line(&mut buttons);
        // 三個按鈕時，第一個是次要的選擇，放到另一邊
        if buttons.len() > 2 {
            buttons[0].x = PAD - 10.0;
        }
    }
    Ok(Page {
        size: (WIDTH, y + row + BAR),
        title,
        note,
        lines,
        end,
        bar,
        buttons,
    })
}

/// 現在的狀態：滑鼠指著哪個按鈕、有沒有按下、整張卡片和內容各有多清楚
struct Moment {
    size: (u32, u32),
    scale: f32,
    progress: f32,
    over: Option<usize>,
    down: Option<usize>,
    card: f32,
    page: f32,
    glass: bool,
}

/// 以整個視窗的中心縮放
pub(crate) fn from_middle(size: (u32, u32), scale: f32, zoom: f32) -> Place {
    Place {
        x: size.0 as f32 / scale * (1.0 - zoom) / 2.0,
        y: size.1 as f32 / scale * (1.0 - zoom) / 2.0,
        zoom,
    }
}

/// 戰術玻璃的底：上緣只有一小條黃色和名稱
fn label(page: &Page, m: &Moment) -> Sheet {
    let (w, h) = page.size;
    Sheet {
        clip: Rect::new(0.0, 0.0, w, h),
        opacity: m.card,
        marks: vec![
            pill(Rect::new(PAD, 16.5, 16.0, 3.0), 1.5, GOLD, 1.0),
            word("LYRISLE".into(), 11.0, (PAD + 22.0, 8.0), WHITE, 0.6),
        ],
        ..Default::default()
    }
}

/// 戰術介面的底：上緣的名稱和斜紋，下載時後面有大大的百分比
fn plate(view: &View, page: &Page, m: &Moment) -> Sheet {
    let (w, h) = page.size;
    let mut marks = tactical::plate(w, h);
    marks.push(word("LYRISLE".into(), 11.0, (PAD, 8.0), WHITE, 0.6));
    let band = Rect::new(w - PAD - 60.0, 12.0, 60.0, 6.0);
    stripes(&mut marks, band, SIGNAL, 0.9);
    if view.progress.is_some() {
        let number = format!("{:02}", (m.progress * 100.0) as u32);
        let size = 84.0;
        let x = w - 18.0 - size * 0.62 * number.len() as f32;
        let at = (x, page.bar.y - size * 1.32);
        marks.push(word(number, size, at, WHITE, 0.07 * m.page));
    }
    Sheet {
        clip: Rect::new(0.0, 0.0, w, h),
        opacity: m.card,
        marks,
        ..Default::default()
    }
}

fn compose(view: &View, page: &Page, m: &Moment) -> Picture {
    let s = m.scale;
    let look = tactical::skin();
    let (sharp, soft) = (look == Skin::Tactical, look == Skin::Soft);
    let base = Paint {
        color: [1.0; 3],
        opacity: m.card * m.page,
        ground: GROUND,
        panel: 0.9,
        stroke: 0.0,
        shadow: 0.0,
        ..Default::default()
    };
    let at = |(x, y): (f32, f32)| ((x * s).round(), (y * s).round());
    let letters = view.title.chars().count() as f32;
    let mut texts = vec![Text {
        text: view.title.clone(),
        style: page.title.0.clone(),
        at: at(page.title.1),
        paint: Paint {
            glass: m.glass && look == Skin::Glass,
            progress: m.progress * (letters + 1.0),
            dim: 1.0,
            stroke: 0.03,
            shadow: 0.7,
            ..base
        },
    }];
    if !view.note.is_empty() {
        texts.push(Text {
            text: view.note.clone(),
            style: page.note.0.clone(),
            at: at(page.note.1),
            paint: Paint {
                opacity: base.opacity * 0.72,
                ..base
            },
        });
    }
    texts.extend(page.lines.iter().map(|(words, style, place)| Text {
        text: words.clone(),
        style: style.clone(),
        at: at(*place),
        paint: Paint {
            opacity: base.opacity * 0.92,
            clip: [0.0, 0.0, f32::MAX, page.end * s],
            fade: [0.0, 0.0, 0.0, 6.0 * s],
            ..base
        },
    }));
    let last = view.buttons.len().saturating_sub(1);
    let chosen = |id: &str| view.chosen == Some(id);
    let buttons = view.buttons.iter().zip(&page.buttons).enumerate();
    Picture {
        size: m.size,
        scale: s,
        color: match look {
            Skin::Tactical => SIGNAL,
            Skin::Soft => GOLD,
            Skin::Glass => WHITE,
        },
        ground: if sharp { tactical::GROUND } else { GROUND },
        panel: if sharp { 0.97 } else { 0.95 },
        slab: look == Skin::Glass,
        frost: soft as u8 as f32,
        veil: tactical::VEIL,
        tint: 0.0,
        soft: soft as u8 as f32,
        radius: tactical::radius(),
        opacity: m.card,
        // 出現和離開時稍微縮放，不是只有淡入淡出
        place: from_middle(m.size, s, 0.94 + 0.06 * m.card),
        frame: None,
        decor: match look {
            Skin::Tactical => vec![plate(view, page, m)],
            Skin::Soft => vec![label(page, m)],
            Skin::Glass => Vec::new(),
        },
        sharp,
        backdrop: 0.0,
        refract: false,
        cut: 0.0,
        corners: (if look == Skin::Glass { 0.7 } else { 0.0 }, 5.0),
        art: None,
        past: 0.0,
        sheets: Vec::new(),
        texts,
        bar: Some(Bar {
            rect: page.bar,
            fill: 0.0,
            round: 0.0,
            track: 1.0,
            opacity: m.page,
            progress: view.progress.map_or(0.0, |_| m.progress),
            labels: Vec::<Label>::new(),
            slider: None,
            grow: 1.0,
            buttons: buttons
                .map(|(i, ((id, label), rect))| Button {
                    icon: "",
                    label: label.to_string(),
                    rect: *rect,
                    hover: (chosen(id) || m.over == Some(i) && m.down.is_none_or(|d| d == i)) as u8
                        as f32,
                    // 選著的一直像按下去一樣，才和滑鼠指著的分得開
                    down: (chosen(id) || m.down == Some(i) && m.over == Some(i)) as u8 as f32,
                    strong: i == last && view.progress.is_none(),
                })
                .collect(),
        }),
    }
}

// ---------- 視窗 ----------

struct State {
    hwnd: HWND,
    shared: Arc<Mutex<View>>,
    clicked: mpsc::Sender<&'static str>,
    painter: Painter,
    surface: Surface,
    behind: Behind,
    view: View,
    page: Page,
    scale: f32,
    /// 位置由卡片決定；使用者拖過之後就不再移回中央
    middle: Option<(i32, i32)>,
    clock: Instant,
    progress: Tween,
    card: Tween,
    fade: Tween,
    down: Option<usize>,
    begun: bool,
    leaving: bool,
    last: Option<Picture>,
}

impl State {
    fn new(
        hwnd: HWND,
        look: Look,
        shared: Arc<Mutex<View>>,
        clicked: mpsc::Sender<&'static str>,
    ) -> Result<Self> {
        let gpu = Gpu::new()?;
        let surface = Surface::new(&gpu, hwnd, (400, 200))?;
        let painter = Painter::new(gpu, Fonts::new(&look.fonts)?)?;
        let view = shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let r = frame::work_area(unsafe {
            MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)
        })?;
        let state = Self {
            page: arrange(&view, &painter.text, 1.0)?,
            hwnd,
            shared,
            clicked,
            painter,
            surface,
            behind: Behind::new(hwnd),
            begun: false,
            view,
            scale: 0.0,
            middle: Some(((r.left + r.right) / 2, (r.top + r.bottom) / 2)),
            clock: Instant::now(),
            progress: Tween::default(),
            card: Tween::default(),
            fade: Tween::at(1.0),
            down: None,
            leaving: false,
            last: None,
        };
        Ok(state)
    }

    /// 改成這一頁需要的大小，中心點不動
    fn place(&self) -> Result<()> {
        let px = |v: f32| (v * self.scale).round() as i32;
        let (w, h) = (px(self.page.size.0), px(self.page.size.1));
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut r)?;
            let (x, y) = self
                .middle
                .unwrap_or(((r.left + r.right) / 2, (r.top + r.bottom) / 2));
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(self.hwnd, None, x - w / 2, y - h / 2, w, h, flags)
        }
    }

    fn button_at(&self, at: POINT) -> Option<usize> {
        let (x, y) = (at.x as f32 / self.scale, at.y as f32 / self.scale);
        self.page.buttons.iter().position(|b| b.contains(x, y))
    }

    fn over(&self) -> Option<usize> {
        self.button_at(frame::cursor(self.hwnd)?)
    }

    fn answer(&self, button: usize) {
        if let Some((answer, _)) = self.view.buttons.get(button).filter(|_| !self.leaving) {
            let _ = self.clicked.send(answer);
        }
    }
}

impl Content for State {
    fn step(&mut self) -> Result<()> {
        let now = self.clock.elapsed().as_secs_f64();
        if self.leaving && !self.card.moving(now) {
            unsafe { PostQuitMessage(0) };
            return Ok(());
        }
        let next = self
            .shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let scale = unsafe { GetDpiForWindow(self.hwnd) as f32 / 96.0 };
        let turned = !next.same_page(&self.view);
        if turned {
            self.fade = Tween::default();
            self.fade.go(1.0, now, 0.4);
            self.progress = Tween::default();
            self.down = None;
        }
        if turned || scale != self.scale || self.view.note != next.note {
            self.page = arrange(&next, &self.painter.text, scale)?;
            self.view = next.clone();
            self.scale = scale;
            // 給螢幕報讀軟體
            let title = HSTRING::from(format!("{}　{}", next.title, next.note));
            let _ = unsafe { SetWindowTextW(self.hwnd, &title) };
            self.place()?;
        }
        self.view = next;
        match self.view.progress {
            Some(to) => self.progress.go(to.clamp(0.0, 1.0), now, 0.4),
            None => self.progress.go(1.0, now, 1.4),
        }

        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut r)? };
        let size = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        let (glass, changed) = self.behind.look(&mut self.painter, &r)?;
        if !self.begun {
            if self.behind.waiting() && now < 0.2 {
                return Ok(());
            }
            self.begun = true;
            self.card.go(1.0, now, 0.35);
        }
        let picture = compose(
            &self.view,
            &self.page,
            &Moment {
                size,
                scale,
                progress: self.progress.get(now),
                over: self.over(),
                down: self.down,
                card: self.card.get(now),
                page: self.fade.get(now),
                glass,
            },
        );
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
        let point = || frame::point(l);
        match msg {
            WM_NCHITTEST => {
                let mut at = point();
                let _ = ScreenToClient(self.hwnd, &mut at);
                // 按鈕以外都當成標題列，拖曳由系統處理
                let hit = match self.button_at(at) {
                    Some(_) => HTCLIENT,
                    None => HTCAPTION,
                };
                return Some(LRESULT(hit as isize));
            }
            WM_SETCURSOR => {
                let shape = match self.over() {
                    Some(_) => IDC_HAND,
                    None => IDC_ARROW,
                };
                SetCursor(LoadCursorW(None, shape).ok());
                return Some(LRESULT(1));
            }
            // 在標題列上連按兩下會放大視窗
            WM_NCLBUTTONDBLCLK => {}
            WM_ENTERSIZEMOVE => self.middle = None,
            WM_LBUTTONDOWN => {
                SetCapture(self.hwnd);
                self.down = self.button_at(point());
            }
            WM_LBUTTONUP => {
                let pressed = self.down.take();
                if let Some(i) = pressed.filter(|_| self.button_at(point()) == pressed) {
                    self.answer(i);
                }
                // 放開滑鼠時系統會再通知一次，先還回狀態才不會卡住
                let _ = ReleaseCapture();
            }
            WM_KEYDOWN if w.0 == VK_RETURN.0 as usize => {
                if self.view.progress.is_none() {
                    self.answer(self.view.buttons.len().wrapping_sub(1));
                }
            }
            WM_KEYDOWN if w.0 == VK_ESCAPE.0 as usize => {
                let _ = self.clicked.send(CLOSE);
            }
            WM_CLOSE => {
                let _ = self.clicked.send(CLOSE);
            }
            LEAVE => {
                self.leaving = true;
                let now = self.clock.elapsed().as_secs_f64();
                self.card.go(0.0, now, 0.25);
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{back, save, Bench};

    fn question() -> View {
        View {
            title: "新版本 1.4.0".into(),
            note: "目前是 1.3.0，下載約 21 MB".into(),
            lines: vec![
                "更新和安裝的畫面重新設計，標題會跟著進度逐字亮起。".into(),
                "可以略過不想裝的版本。".into(),
            ],
            buttons: vec![("skip", "略過這版"), ("later", "稍後"), ("now", "現在更新")],
            ..Default::default()
        }
    }

    fn shot(bench: &mut Bench, name: &str, view: &View, progress: f32, glass: bool) {
        for scale in [1.0, 1.25] {
            let page = arrange(view, &bench.painter.text, scale).unwrap();
            let size = (
                (page.size.0 * scale).round() as u32,
                (page.size.1 * scale).round() as u32,
            );
            let photo = back(size, |x, y| {
                let v = |f: f32| ((((x * f + y * 0.02).sin()) * 0.5 + 0.5) * 150.0 + 60.0) as u8;
                [v(0.02), v(0.03), v(0.05)]
            });
            if glass || tactical::skin() == Skin::Soft {
                bench.look(&photo, size);
            }
            let moment = Moment {
                size,
                scale,
                progress,
                over: Some(1),
                down: None,
                card: 1.0,
                page: 1.0,
                glass,
            };
            let picture = compose(view, &page, &moment);
            let style = match tactical::skin() {
                Skin::Tactical => "",
                Skin::Soft => "soft-",
                Skin::Glass => "glass-",
            };
            save(
                &format!("card-{style}{name}-{scale}"),
                size,
                &bench.render(&photo, &picture),
            );
        }
    }

    #[test]
    fn previews() {
        let bench = &mut Bench::new();
        for style in ["tactical", "soft", "glass"] {
            tactical::set(style);
            previews_of_one_style(bench);
        }
    }

    fn previews_of_one_style(bench: &mut Bench) {
        shot(bench, "question", &question(), 1.0, false);
        let loading = View {
            title: "正在更新到 1.4.0".into(),
            note: "已下載 12.4 / 21.3 MB".into(),
            progress: Some(0.58),
            buttons: vec![("cancel", "取消")],
            ..Default::default()
        };
        shot(bench, "loading", &loading, 0.58, false);
        let hero = |note: &str, buttons| View {
            title: "詞島".into(),
            note: note.into(),
            hero: true,
            buttons,
            ..Default::default()
        };
        let ready = View {
            chosen: Some("zh"),
            ..hero(
                "版本 1.4.0",
                vec![
                    ("zh", "繁體中文"),
                    ("en", "English"),
                    ("ja", "日本語"),
                    ("install", "安裝"),
                ],
            )
        };
        shot(bench, "setup", &ready, 1.0, tactical::skin() == Skin::Glass);
        let busy = View {
            progress: Some(0.5),
            ..hero("正在安裝…", Vec::new())
        };
        shot(
            bench,
            "setup-busy",
            &busy,
            0.5,
            tactical::skin() == Skin::Glass,
        );
    }

    #[test]
    fn buttons_stay_apart_and_inside() {
        // 重疊的話，按「現在更新」可能變成「略過這版」
        let bench = Bench::new();
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let page = arrange(&question(), &bench.painter.text, scale).unwrap();
            let mut end = 0.0;
            for b in &page.buttons {
                assert!(b.x >= end, "{scale}");
                end = b.x + b.w;
            }
            assert!(end <= WIDTH && page.buttons[0].y + 34.0 <= page.size.1);
        }
    }

    #[test]
    fn long_notes_do_not_push_the_buttons_off_the_screen() {
        let bench = Bench::new();
        let view = View {
            lines: vec!["很長的更新內容".repeat(20); 12],
            ..question()
        };
        let page = arrange(&view, &bench.painter.text, 1.0).unwrap();
        assert!(page.size.1 < 540.0);
    }

    /// 會真的跳出一張卡片一下子，所以平常不跑：
    /// cargo test -p render real_card -- --ignored
    #[test]
    #[ignore]
    fn real_card() {
        use windows::Win32::UI::HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        // 螢幕有縮放時，座標才不會被系統換算過
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let look = || Look {
            fonts: concat!(env!("CARGO_MANIFEST_DIR"), "/../../fonts").into(),
            main: false,
        };
        for _ in 0..2 {
            let card = Card::open(look(), question()).unwrap();
            let hwnd = HWND(card.hwnd as _);
            std::thread::sleep(std::time::Duration::from_millis(700));
            assert!(unsafe { IsWindowVisible(hwnd).as_bool() });
            assert_eq!(card.pressed(), None);
            let mut before = RECT::default();
            unsafe { GetWindowRect(hwnd, &mut before).unwrap() };
            card.show(View {
                title: "正在更新到 1.4.0".into(),
                progress: Some(0.5),
                ..Default::default()
            });
            std::thread::sleep(std::time::Duration::from_millis(500));
            let mut after = RECT::default();
            unsafe { GetWindowRect(hwnd, &mut after).unwrap() };
            assert!(after.bottom - after.top < before.bottom - before.top);
            assert!((after.top + after.bottom - before.top - before.bottom).abs() <= 2);
            unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
            assert_eq!(card.wait(), CLOSE);
            drop(card);
            assert!(!unsafe { IsWindow(Some(hwnd)).as_bool() }, "關閉後不能留著");
        }
    }
}
