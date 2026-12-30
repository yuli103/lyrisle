//! 系統匣的右鍵選單，樣子和設定視窗一樣。選了、按 Esc 或點到別的地方就關掉。

use crate::{
    card::from_middle,
    fonts::Fonts,
    frame::{self, Behind, Content},
    painter::{Mark, Painter, Picture, Rect, Sheet, GROUND, WHITE},
    panel::{fill, plain},
    surface::Surface,
    tactical::{self, block, pill, stripes, Skin, GOLD, SIGNAL},
    text::{Rasterizer, Style},
    tween::Tween,
    Gpu,
};
use std::{path::PathBuf, sync::mpsc, time::Instant};
use windows::{
    core::{Result, HSTRING},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST},
        UI::{
            Controls::WM_MOUSELEAVE, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

const PAD: f32 = 8.0;
const HEAD: f32 = 38.0;
const HIGH: f32 = 34.0;
/// 分隔線佔的高度
const LINE: f32 = 11.0;
/// 名稱和快捷鍵之間至少留多少
const GAP: f32 = 36.0;
const NARROW: f32 = 250.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub id: &'static str,
    pub label: String,
    /// 右邊的小字，放快捷鍵
    pub keys: String,
    pub off: bool,
    /// 上面有一條分隔線
    pub line: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// 最上面一行，只是說明，不能按
    pub title: String,
    pub rows: Vec<Row>,
}

/// 在滑鼠旁邊打開，等到關掉為止。回傳選了哪一項
pub fn ask(fonts: PathBuf, view: View) -> Result<Option<&'static str>> {
    let (picked, picks) = mpsc::channel();
    frame::open("menu", false, true, move |hwnd| {
        State::new(hwnd, fonts, view, picked)
    })?;
    Ok(picks.recv().ok())
}

struct Page {
    size: (f32, f32),
    marks: Vec<Mark>,
    rows: Vec<Rect>,
}

fn arrange(view: &View, text: &Rasterizer) -> Result<Page> {
    let (big, small) = (plain(14.0), plain(12.0));
    let mut width = NARROW;
    for row in &view.rows {
        let (label, keys) = (
            text.measure(&row.label, &big)?.0,
            text.measure(&row.keys, &small)?.0,
        );
        let gap = if row.keys.is_empty() { 0.0 } else { GAP };
        width = width.max((label + gap + keys).ceil() + PAD * 2.0 + 24.0);
    }
    let left = PAD + 12.0;
    let word = |words: &str, style: Style, x: f32, (y, h): (f32, f32), alpha: f32| {
        let high = text.measure(words, &style)?.1;
        Ok::<_, windows::core::Error>(Mark::Word {
            text: words.into(),
            at: (x, y + (h - high) / 2.0),
            style,
            color: WHITE,
            alpha,
        })
    };
    let title = Style {
        wrap: width - left * 2.0,
        trim: true,
        ..plain(12.5)
    };
    let mut marks = vec![word(&view.title, title, left, (PAD, HEAD - PAD), 0.62)?];
    let (mut y, mut rows) = (HEAD, Vec::new());
    for row in &view.rows {
        if row.line {
            let line = Rect::new(left, y + LINE / 2.0, width - left * 2.0, 1.0);
            marks.push(fill(line, 0.0, WHITE, 0.14));
            y += LINE;
        }
        let dim = if row.off { 0.38 } else { 1.0 };
        marks.push(word(&row.label, big.clone(), left, (y, HIGH), 0.95 * dim)?);
        if !row.keys.is_empty() {
            let w = text.measure(&row.keys, &small)?.0;
            let x = width - left - w;
            marks.push(word(&row.keys, small.clone(), x, (y, HIGH), 0.55 * dim)?);
        }
        rows.push(Rect::new(PAD, y, width - PAD * 2.0, HIGH));
        y += HIGH;
    }
    Ok(Page {
        size: (width, y + PAD),
        marks,
        rows,
    })
}

/// 左上角放在滑鼠的位置，放不下就往左、往上翻，不超出工作區
fn place(at: (i32, i32), (w, h): (i32, i32), area: &RECT) -> (i32, i32) {
    let one = |at: i32, size: i32, least: i32, most: i32| {
        let from = if at + size > most { at - size } else { at };
        from.min(most - size).max(least)
    };
    (
        one(at.0, w, area.left, area.right),
        one(at.1, h, area.top, area.bottom),
    )
}

/// 往下或往上找下一個可以選的，到底就繞回來
fn step(rows: &[Row], from: Option<usize>, down: bool) -> Option<usize> {
    let n = rows.len();
    let start = from.unwrap_or(if down { n.wrapping_sub(1) } else { 0 });
    (1..=n)
        .map(|k| (start.wrapping_add(if down { k } else { n - k })) % n)
        .find(|i| !rows[*i].off)
}

/// 亮起的底色：在哪個高度、多亮
#[derive(Default)]
struct Light {
    y: Tween,
    alpha: Tween,
}

impl Light {
    fn go(&mut self, to: Option<&Rect>, now: f64) {
        if let Some(rect) = to {
            // 剛亮起時直接出現在那一項，之後才滑過去
            let time = if self.alpha.get(now) > 0.0 { 0.14 } else { 0.0 };
            self.y.go(rect.y, now, time);
        }
        self.alpha
            .go(if to.is_some() { 0.16 } else { 0.0 }, now, 0.12);
    }
}

fn compose(
    page: &Page,
    light: &Light,
    size: (u32, u32),
    scale: f32,
    card: f32,
    now: f64,
) -> Picture {
    let look = tactical::skin();
    let (sharp, soft) = (look == Skin::Tactical, look == Skin::Soft);
    let mut marks = Vec::new();
    if sharp {
        let (w, h) = page.size;
        marks = tactical::plate(w, h);
        // 標題左邊的色塊、下面的線和斜紋
        marks.push(block(0.0, 14.0, 4.0, HEAD - PAD - 12.0, SIGNAL, 1.0));
        // 第一項上面本來就有線的話，不要再畫一條
        let line = match page.rows.first() {
            Some(row) if row.y > HEAD => HEAD + LINE / 2.0,
            _ => {
                marks.push(block(PAD, HEAD - 3.0, w - PAD * 2.0, 1.0, WHITE, 0.22));
                HEAD - 3.0
            }
        };
        let band = Rect::new(w - PAD - 46.0, line - 2.0, 34.0, 5.0);
        stripes(&mut marks, band, WHITE, 0.55);
    }
    if soft {
        // 標題左邊的黃色短條
        let bar = Rect::new(PAD + 2.0, PAD + (HEAD - PAD * 2.0) / 2.0 - 3.0, 3.0, 14.0);
        marks.push(pill(bar, 1.5, GOLD, 1.0));
    }
    if let Some(row) = page.rows.first() {
        let (y, alpha) = (light.y.get(now), light.alpha.get(now));
        let rect = Rect::new(row.x, y, row.w, row.h);
        let radius = match look {
            Skin::Tactical => 0.0,
            Skin::Soft => 12.0,
            Skin::Glass => 9.0,
        };
        marks.push(fill(rect, radius, WHITE, alpha));
        if sharp {
            marks.push(block(row.x, y, 3.0, row.h, SIGNAL, (alpha * 6.0).min(1.0)));
        }
    }
    marks.extend(page.marks.iter().cloned());
    Picture {
        size,
        scale,
        color: WHITE,
        ground: if sharp { tactical::GROUND } else { GROUND },
        panel: 0.97,
        slab: look == Skin::Glass,
        frost: soft as u8 as f32,
        veil: tactical::VEIL,
        sharp,
        radius: tactical::radius(),
        opacity: card,
        place: from_middle(size, scale, 0.94 + 0.06 * card),
        sheets: vec![Sheet {
            clip: Rect::new(0.0, 0.0, page.size.0, page.size.1),
            opacity: 1.0,
            marks,
            ..Default::default()
        }],
        ..Default::default()
    }
}

struct State {
    hwnd: HWND,
    picked: mpsc::Sender<&'static str>,
    painter: Painter,
    surface: Surface,
    behind: Behind,
    view: View,
    page: Page,
    scale: f32,
    clock: Instant,
    card: Tween,
    light: Light,
    /// 滑鼠或鍵盤現在指著哪一項
    at: Option<usize>,
    begun: bool,
    leaving: bool,
    last: Option<Picture>,
}

impl State {
    fn new(
        hwnd: HWND,
        fonts: PathBuf,
        view: View,
        picked: mpsc::Sender<&'static str>,
    ) -> Result<Self> {
        let gpu = Gpu::new()?;
        let surface = Surface::new(&gpu, hwnd, (400, 200))?;
        let painter = Painter::new(gpu, Fonts::new(&fonts)?)?;
        let page = arrange(&view, &painter.text)?;
        let mut at = POINT::default();
        let scale = unsafe {
            let _ = GetCursorPos(&mut at);
            let area = frame::work_area(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST))?;
            // 先移到那個螢幕，才讀得到它的縮放比例
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(hwnd, None, area.left, area.top, 0, 0, flags | SWP_NOSIZE)?;
            let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
            let px = |v: f32| (v * scale).round() as i32;
            let size = (px(page.size.0), px(page.size.1));
            let (x, y) = place((at.x, at.y), size, &area);
            SetWindowPos(hwnd, None, x, y, size.0, size.1, flags)?;
            let _ = SetWindowTextW(hwnd, &HSTRING::from(&view.title));
            scale
        };
        Ok(Self {
            behind: Behind::new(hwnd),
            hwnd,
            picked,
            painter,
            surface,
            view,
            page,
            scale,
            clock: Instant::now(),
            card: Tween::default(),
            light: Light::default(),
            at: None,
            begun: false,
            leaving: false,
            last: None,
        })
    }

    fn row_at(&self, p: POINT) -> Option<usize> {
        let (x, y) = (p.x as f32 / self.scale, p.y as f32 / self.scale);
        let hit = self.page.rows.iter().position(|r| r.contains(x, y))?;
        (!self.view.rows[hit].off).then_some(hit)
    }

    fn leave(&mut self) {
        if !self.leaving {
            self.leaving = true;
            let now = self.clock.elapsed().as_secs_f64();
            self.card.go(0.0, now, 0.14);
        }
    }

    fn pick(&mut self, row: Option<usize>) {
        if let Some(i) = row.filter(|_| !self.leaving) {
            let _ = self.picked.send(self.view.rows[i].id);
            self.leave();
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
        // 沒有取得焦點時收不到離開的通知，所以也看滑鼠有沒有按在外面
        let pressed = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } < 0;
        if now > 0.25
            && (pressed(VK_LBUTTON) || pressed(VK_RBUTTON))
            && frame::cursor(self.hwnd).is_none()
        {
            self.leave();
        }
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut r)? };
        let (_, changed) = self.behind.look(&mut self.painter, &r)?;
        if !self.begun {
            if self.behind.waiting() && now < 0.2 {
                return Ok(());
            }
            self.begun = true;
            self.card.go(1.0, now, 0.18);
        }
        self.light.go(self.at.map(|i| &self.page.rows[i]), now);
        let size = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        let card = self.card.get(now);
        let picture = compose(&self.page, &self.light, size, self.scale, card, now);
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
        match msg {
            WM_ACTIVATE if w.0 & 0xffff == WA_INACTIVE as usize => self.leave(),
            WM_CLOSE => self.leave(),
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(None, IDC_ARROW).ok());
                return Some(LRESULT(1));
            }
            WM_MOUSEMOVE => {
                self.at = self.row_at(frame::point(l));
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    ..Default::default()
                };
                let _ = TrackMouseEvent(&mut track);
            }
            WM_MOUSELEAVE => self.at = None,
            WM_LBUTTONUP | WM_RBUTTONUP => self.pick(self.row_at(frame::point(l))),
            WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) {
                VK_ESCAPE => self.leave(),
                VK_DOWN => self.at = step(&self.view.rows, self.at, true),
                VK_UP => self.at = step(&self.view.rows, self.at, false),
                VK_RETURN | VK_SPACE => self.pick(self.at),
                _ => {}
            },
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

/// 測試用：指著第 at 項的樣子
#[cfg(any(test, feature = "testing"))]
pub fn sample_picture(text: &Rasterizer, view: &View, at: usize, scale: f32) -> Picture {
    let page = arrange(view, text).unwrap();
    let px = |v: f32| (v * scale).round() as u32;
    let mut light = Light::default();
    light.go(Some(&page.rows[at]), -1.0);
    let size = (px(page.size.0), px(page.size.1));
    compose(&page, &light, size, scale, 1.0, 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_never_leaves_the_screen() {
        // 工作列在下面、左邊的螢幕，以及座標是負的第二個螢幕
        let size = (300, 400);
        for area in [
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1032,
            },
            RECT {
                left: 60,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            RECT {
                left: -1280,
                top: -200,
                right: 0,
                bottom: 824,
            },
        ] {
            for x in [area.left - 40, (area.left + area.right) / 2, area.right - 1] {
                for y in [area.top, (area.top + area.bottom) / 2, area.bottom + 30] {
                    let (l, t) = place((x, y), size, &area);
                    assert!(l >= area.left && l + size.0 <= area.right, "{x}");
                    assert!(t >= area.top && t + size.1 <= area.bottom, "{y}");
                }
            }
        }
    }

    #[test]
    fn the_keyboard_skips_what_cannot_be_chosen() {
        let row = |off| Row {
            off,
            ..Default::default()
        };
        let rows = [row(true), row(false), row(true), row(false)];
        assert_eq!(step(&rows, None, true), Some(1));
        assert_eq!(step(&rows, Some(1), true), Some(3));
        assert_eq!(step(&rows, Some(3), true), Some(1));
        assert_eq!(step(&rows, None, false), Some(3));
        assert_eq!(step(&rows, Some(1), false), Some(3));
        assert_eq!(step(&[row(true)], None, true), None);
        assert_eq!(step(&[], None, true), None);
    }

    /// 會真的跳出選單一下子，所以平常不跑：
    /// cargo test -p render real_menu -- --ignored
    #[test]
    #[ignore]
    fn real_menu() {
        let fonts: PathBuf = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fonts").into();
        let view = View {
            title: "示範曲".into(),
            rows: vec![Row {
                id: "one",
                label: "第一項".into(),
                ..Default::default()
            }],
        };
        for (keys, answer) in [
            (&[VK_DOWN, VK_RETURN][..], Some("one")),
            (&[VK_ESCAPE][..], None),
        ] {
            let (fonts, view) = (fonts.clone(), view.clone());
            let menu = std::thread::spawn(move || ask(fonts, view).unwrap());
            std::thread::sleep(std::time::Duration::from_millis(700));
            unsafe {
                let class = HSTRING::from("lyrisle-menu");
                let hwnd = FindWindowW(&class, None).unwrap();
                assert!(IsWindowVisible(hwnd).as_bool());
                for key in keys {
                    PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(0))
                        .unwrap();
                }
            }
            assert_eq!(menu.join().unwrap(), answer);
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    }
}
