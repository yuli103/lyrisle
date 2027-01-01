//! 懸浮視窗：建立、位置、拖曳、縮放與滑鼠穿透。畫面由 overlay 畫。
//!
//! 視窗在自己的執行緒上，只負責把事情轉告出去，不做會卡住的事，拖曳才會順。

use crate::{
    render::painter::Rect,
    settings::{Bounds, Layout},
};
use std::{
    cell::{Cell, OnceCell},
    sync::{mpsc, Arc, Mutex, MutexGuard},
};
use windows::{
    core::{s, w, Result, BOOL, HSTRING, PWSTR},
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Dwm::{
            DwmFlush, DwmGetWindowAttribute, DwmSetWindowAttribute, DWMNCRP_DISABLED,
            DWMWA_CLOAKED, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
            DWMWCP_DONOTROUND,
        },
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromRect,
            MonitorFromWindow, ScreenToClient, HDC, HMONITOR, MONITORINFO,
            MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
        },
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        UI::{
            Controls::{
                InitCommonControlsEx, ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, TOOLTIPS_CLASSW,
                TTF_SUBCLASS, TTM_ADDTOOLW, TTM_DELTOOLW, TTM_SETMAXTIPWIDTH, TTS_ALWAYSTIP,
                TTS_NOPREFIX, TTTOOLINFOW,
            },
            HiDpi::{
                GetDpiForMonitor, GetDpiForWindow, SetThreadDpiAwarenessContext,
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
            },
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE},
            WindowsAndMessaging::*,
        },
    },
};

const MARGIN: f64 = 40.0;
/// 通知視窗執行緒更新提示文字的範圍
const TIPS_CHANGED: u32 = WM_APP + 1;
/// 通知視窗執行緒顯示或收起滑鼠游標
const CURSOR_CHANGED: u32 = WM_APP + 2;
/// 視窗動過了；等系統排好位置，才知道是不是貼齊的
const SETTLED: u32 = WM_APP + 3;
/// 有這兩個樣式，Windows 才肯讓視窗貼齊分割和從邊緣縮放；外框另外藏起來
const SNAPPABLE: WINDOW_STYLE = WINDOW_STYLE(WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0);
/// 右鍵拖到離螢幕邊緣這麼近就貼齊
const SNAP_EDGE: f64 = 8.0;

fn min_size(layout: Layout) -> (f64, f64) {
    match layout {
        Layout::Mincho => (96.0, 160.0),
        Layout::Classic => (210.0, 44.0),
    }
}

/// 滑鼠在視窗上發生的事。座標是視窗裡的實際像素
#[derive(Debug, PartialEq)]
pub enum Mouse {
    Move,
    Press(i32, i32),
    Release(i32, i32),
    /// 操作被系統中斷
    Cancel,
}

pub struct Handlers {
    pub mouse: Box<dyn Fn(Mouse)>,
    /// 位置或大小變了
    pub moved: Box<dyn Fn(Bounds)>,
    /// 停在新的位置，要記起來。貼齊分割的位置是暫時的，不會通知
    pub settled: Box<dyn Fn(Bounds)>,
    /// 用鍵盤或連按兩下觸發的指令
    pub command: Box<dyn Fn(&'static str)>,
    /// 使用者按了 Alt+F4，視窗已經隱藏
    pub hidden: Box<dyn Fn()>,
}

/// 滑鼠在哪裡該做什麼；由畫面決定，單位是實際像素。沒有列到的地方都可以拖曳
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hits {
    /// 工具列，按鈕周圍不能拖曳，差一點沒點到也不會變成在拖視窗
    pub bar: Option<Rect>,
    /// 工具列上的歌名，可以抓著拖曳
    pub song: Option<Rect>,
    pub buttons: Vec<(Rect, String)>,
    pub grip: Rect,
    /// 邊緣多寬可以拉著縮放；0 是不能縮放
    pub edge: f32,
    pub layout: Layout,
    /// 占滿螢幕，不能拖曳
    pub full: bool,
    /// 滑鼠停了一陣子，把游標收起來
    pub idle: bool,
    /// 工具列換成滑桿時，點歌詞是要收起它，不是拖曳視窗
    pub modal: bool,
    /// 點了也不搶走焦點，正在全螢幕的遊戲才不會跳出來
    pub passive: bool,
}

impl Hits {
    /// size 是視窗的大小
    fn at(&self, x: i32, y: i32, size: (i32, i32)) -> Spot {
        let (x, y) = (x as f32, y as f32);
        let inside = |r: &Rect| r.contains(x, y);
        if inside(&self.grip) {
            Spot::Grip
        } else if self.buttons.iter().any(|(r, _)| inside(r)) {
            Spot::Button
        } else if let Some(edge) = self.edge_at(x, y, size) {
            Spot::Edge(edge)
        } else if self.bar.as_ref().is_some_and(inside) && !self.song.as_ref().is_some_and(inside) {
            Spot::Bar
        } else if self.modal {
            Spot::Bar
        } else {
            Spot::Drag
        }
    }

    /// 在哪一邊或哪個角上，用系統的 HT 代號表示
    fn edge_at(&self, x: f32, y: f32, (w, h): (i32, i32)) -> Option<u32> {
        if self.edge <= 0.0 {
            return None;
        }
        let side = |v: f32, len: i32, reach: f32| (v < reach, v >= len as f32 - reach);
        let (left, right) = side(x, w, self.edge);
        let (top, bottom) = side(y, h, self.edge);
        if !(left || right || top || bottom) {
            return None;
        }
        // 角落沿著邊多留一點，比較好抓
        let (near_left, near_right) = side(x, w, self.edge * 2.0);
        let (near_top, near_bottom) = side(y, h, self.edge * 2.0);
        Some(match (near_left, near_right, near_top, near_bottom) {
            (true, _, true, _) => HTTOPLEFT,
            (_, true, true, _) => HTTOPRIGHT,
            (true, _, _, true) => HTBOTTOMLEFT,
            (_, true, _, true) => HTBOTTOMRIGHT,
            _ if left => HTLEFT,
            _ if right => HTRIGHT,
            _ if top => HTTOP,
            _ => HTBOTTOM,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Grip,
    Edge(u32),
    Button,
    Bar,
    Drag,
}

/// 貼齊分割的狀態
#[derive(Default)]
struct Dock {
    /// 程式自己放到分割位置的；系統貼齊的另外問系統
    held: Option<Bounds>,
    /// 貼齊之前的位置，拖出來時要變回這個大小
    normal: Option<Bounds>,
    /// 還在拖，先不要記位置
    dragging: bool,
    /// 程式正在分幾步移動視窗，中間的位置不算數
    placing: u32,
}

type Shared<T> = Arc<Mutex<T>>;

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|e| e.into_inner())
}

/// 可以在任何執行緒上使用。HWND 不能跨執行緒傳遞，所以存原始數值
#[derive(Clone)]
pub struct Window {
    pub handle: isize,
    /// 變換樣子的途中蓋住整個螢幕的透明視窗，只用來畫動畫
    pub veil: isize,
    hits: Shared<Hits>,
    dock: Shared<Dock>,
}

struct State {
    handlers: Handlers,
    hits: Shared<Hits>,
    dock: Shared<Dock>,
    tips: HWND,
    tip_count: Cell<usize>,
}

thread_local! {
    static STATE: OnceCell<State> = const { OnceCell::new() };
}

impl Window {
    /// 建立後是隱藏的，畫面準備好再呼叫 show
    pub fn create(handlers: impl FnOnce() -> Handlers + Send + 'static) -> Result<Self> {
        let hits = Arc::new(Mutex::new(Hits::default()));
        let shared = hits.clone();
        let dock = Shared::<Dock>::default();
        let docked = dock.clone();
        let (sender, created) = mpsc::channel();
        std::thread::Builder::new()
            .name("window".into())
            .spawn(move || unsafe {
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let made = build();
                if let Ok((_, tips, _)) = &made {
                    let state = State {
                        handlers: handlers(),
                        hits: shared,
                        dock: docked,
                        tips: *tips,
                        tip_count: Cell::default(),
                    };
                    STATE.with(|s| s.set(state).ok());
                }
                let _ = sender.send(made.map(|(hwnd, _, veil)| (hwnd.0 as isize, veil.0 as isize)));
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    DispatchMessageW(&msg);
                }
            })
            .expect("無法建立視窗執行緒");
        let (handle, veil) = created.recv().expect("視窗執行緒意外結束")?;
        Ok(Self {
            handle,
            veil,
            hits,
            dock,
        })
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.handle as _)
    }

    pub fn show(&self) {
        // 不搶走正在用的視窗的焦點；SW_SHOWNOACTIVATE 會把貼齊的視窗變回原本的大小
        let _ = unsafe { ShowWindow(self.hwnd(), SW_SHOWNA) };
    }

    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.hwnd(), SW_HIDE) };
    }

    pub fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd()).as_bool() }
    }

    #[cfg(test)]
    pub fn close(&self) {
        let _ = unsafe { PostMessageW(Some(self.hwnd()), WM_APP, WPARAM(0), LPARAM(0)) };
    }

    pub fn scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd()) as f32 / 96.0 }
    }

    pub fn bounds(&self) -> Option<Bounds> {
        bounds(self.hwnd())
    }

    /// 滑鼠在視窗範圍裡的位置，滑鼠穿透時也問得到
    pub fn cursor(&self) -> Option<(i32, i32)> {
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at) }.ok()?;
        let own = self.bounds()?;
        let (x, y) = (at.x - own.x, at.y - own.y);
        let inside = (0..own.width as i32).contains(&x) && (0..own.height as i32).contains(&y);
        let seen = topmost(self.hwnd()) || !hidden_at(self.hwnd(), at);
        (inside && seen).then_some((x, y))
    }

    /// 滑鼠相對於視窗的位置，不管在不在裡面
    pub fn pointer_anywhere(&self) -> Option<(i32, i32)> {
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at) }.ok()?;
        let own = self.bounds()?;
        Some((at.x - own.x, at.y - own.y))
    }

    /// 把畫動畫用的視窗蓋在整個螢幕上，這時裡面還沒有東西。自己仍然算顯示中，焦點也還在
    pub fn cover_up(&self, area: Bounds) {
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let (w, h) = (area.width as i32, area.height as i32);
        let veil = HWND(self.veil as _);
        unsafe {
            let _ = SetWindowPos(veil, Some(HWND_TOPMOST), area.x, area.y, w, h, flags);
        }
        self.settle();
    }

    /// 等到目前為止的變動都真的出現在螢幕上
    pub fn settle(&self) {
        let _ = unsafe { DwmFlush() };
    }

    /// 動畫結束，收起畫動畫用的視窗；裡面的東西要先換回自己這邊
    pub fn uncover(&self) {
        let _ = unsafe { ShowWindow(HWND(self.veil as _), SW_HIDE) };
    }

    /// 滑鼠在視窗裡的位置；被別的視窗擋住時不算
    pub fn pointer(&self) -> Option<(i32, i32)> {
        let mut at = POINT::default();
        unsafe {
            GetCursorPos(&mut at).ok()?;
            if WindowFromPoint(at) != self.hwnd() {
                return None;
            }
            ScreenToClient(self.hwnd(), &mut at).ok().ok()?;
        }
        Some((at.x, at.y))
    }

    /// 鎖定時滑鼠穿透到後面的視窗
    pub fn set_click_through(&self, on: bool) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE);
            let through = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
            let next = if on {
                style | through
            } else {
                style & !through
            };
            if next == style {
                return;
            }
            SetWindowLongPtrW(self.hwnd(), GWL_EXSTYLE, next);
            if on {
                let _ = SetLayeredWindowAttributes(self.hwnd(), COLORREF(0), 255, LWA_ALPHA);
            }
        }
    }

    /// 讓截圖和螢幕擷取拍不到這個視窗；折射玻璃才不會拍到自己。回傳有沒有成功
    pub fn set_hidden_from_capture(&self, on: bool) -> bool {
        let mode = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        // 畫動畫用的也要，否則動畫結束時玻璃會折射到還沒收起來的歌詞
        let hide = |hwnd| unsafe { SetWindowDisplayAffinity(hwnd, mode).is_ok() };
        hide(self.hwnd()) & hide(HWND(self.veil as _))
    }

    pub fn set_hits(&self, next: Hits) {
        let mut hits = lock(&self.hits);
        if *hits == next {
            return;
        }
        let tips = hits.buttons != next.buttons;
        let cursor = hits.idle != next.idle;
        *hits = next;
        drop(hits);
        if cursor {
            let _ =
                unsafe { PostMessageW(Some(self.hwnd()), CURSOR_CHANGED, WPARAM(0), LPARAM(0)) };
        }
        if tips {
            let _ = unsafe { PostMessageW(Some(self.hwnd()), TIPS_CHANGED, WPARAM(0), LPARAM(0)) };
        }
    }

    /// 移到上次的位置；位置已經不在任何螢幕上就用預設值
    pub fn place(&self, layout: Layout, saved: Option<Bounds>) -> Result<()> {
        self.home(layout, saved).map_or(Ok(()), |b| self.put(b))
    }

    /// 小視窗該在的位置
    pub fn home(&self, layout: Layout, saved: Option<Bounds>) -> Option<Bounds> {
        let areas = monitors();
        Some(
            match saved.filter(|b| areas.iter().any(|a| visible(b, &a.work))) {
                Some(bounds) => bounds,
                None => {
                    let main =
                        unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
                    let main = Monitor::read(main)?;
                    default_bounds(layout, main.work, main.scale)
                }
            },
        )
    }

    pub fn put(&self, bounds: Bounds) -> Result<()> {
        // 已經在這裡就別動，否則系統會取消貼齊
        if self.bounds() == Some(bounds) {
            return Ok(());
        }
        lock(&self.dock).placing += 1;
        self.unzoom();
        let done = self.put_in_steps(bounds);
        lock(&self.dock).placing -= 1;
        self.check_settled();
        done
    }

    /// 請視窗的執行緒看一次停在哪裡
    fn check_settled(&self) {
        let _ = unsafe { PostMessageW(Some(self.hwnd()), SETTLED, WPARAM(0), LPARAM(0)) };
    }

    fn put_in_steps(&self, bounds: Bounds) -> Result<()> {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let (width, height) = (bounds.width as i32, bounds.height as i32);
        // 先移動再改大小：移到縮放比例不同的螢幕時，會自動調整一次大小
        unsafe {
            SetWindowPos(
                self.hwnd(),
                None,
                bounds.x,
                bounds.y,
                0,
                0,
                flags | SWP_NOSIZE,
            )?;
            SetWindowPos(self.hwnd(), None, bounds.x, bounds.y, width, height, flags)
        }
    }

    /// 只有小視窗可以貼齊和縮放；靈動島和全螢幕的大小是固定的
    pub fn set_snappable(&self, on: bool) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd(), GWL_STYLE);
            let bits = SNAPPABLE.0 as isize;
            let next = if on { style | bits } else { style & !bits };
            if next == style {
                return;
            }
            SetWindowLongPtrW(self.hwnd(), GWL_STYLE, next);
            let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.hwnd(), None, 0, 0, 0, 0, keep | SWP_FRAMECHANGED);
        }
    }

    /// 自己設定位置之前，先離開最大化
    fn unzoom(&self) {
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd(), GWL_STYLE);
            let zoomed = WS_MAXIMIZE.0 as isize;
            if style & zoomed != 0 {
                SetWindowLongPtrW(self.hwnd(), GWL_STYLE, style & !zoomed);
            }
        }
    }

    /// 和其他視窗分割畫面，或最大化時的位置
    pub fn snapped(&self) -> Option<Bounds> {
        snapped(self.hwnd(), &self.dock)
    }

    /// 接下來要放到這個分割的位置，不當成一般的位置記下來
    pub fn hold_at(&self, bounds: Option<Bounds>) {
        lock(&self.dock).held = bounds;
    }

    /// 貼齊時換了版面，拖出來要用新版面的大小
    pub fn set_normal(&self, bounds: Option<Bounds>) {
        lock(&self.dock).normal = bounds;
    }

    /// 開始用右鍵拖。貼齊的視窗先變回原本的大小，並回傳左上角因此移了多少
    pub fn grab(&self) -> (i32, i32) {
        let normal = {
            let mut dock = lock(&self.dock);
            dock.dragging = true;
            dock.normal
        };
        let mut at = POINT::default();
        let (Some(from), Some(normal)) = (self.snapped(), normal) else {
            return (0, 0);
        };
        if unsafe { GetCursorPos(&mut at) }.is_err() {
            return (0, 0);
        }
        let to = pulled_out(from, normal, (at.x, at.y));
        let _ = self.put(to);
        (to.x - from.x, to.y - from.y)
    }

    /// 右鍵放開。在螢幕邊緣就貼齊，和系統用左鍵拖的規則一樣
    pub fn drop_at(&self, x: i32, y: i32) {
        let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        let to = Monitor::read(monitor)
            .filter(|_| snapping_allowed())
            .and_then(|m| m.snap(x, y));
        if let Some(to) = to {
            self.hold_at(Some(to));
            let _ = self.put(to);
        }
        lock(&self.dock).dragging = false;
        self.check_settled();
    }

    /// 目前在哪個螢幕上
    pub fn here(&self) -> Option<Monitor> {
        Monitor::read(self.monitor())
    }

    fn monitor(&self) -> HMONITOR {
        unsafe { MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST) }
    }

    /// 由左到右的下一個螢幕；只有一個螢幕時是 None
    pub fn next_monitor(&self) -> Option<Monitor> {
        let here = Monitor::read(self.monitor())?;
        let all = monitors();
        let at = all.iter().position(|m| *m == here)?;
        (all.len() > 1).then(|| all[(at + 1) % all.len()])
    }

    /// 這個螢幕有沒有被其他程式的全螢幕畫面占滿
    pub fn covered(&self) -> Cover {
        let Some(monitor) = Monitor::read(self.monitor()) else {
            return Cover::None;
        };
        let mut shell = 0;
        unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut shell)) };
        let mut search = Search {
            own: self.hwnd(),
            passed: false,
            skip: [std::process::id(), shell],
            screen: monitor,
            found: Cover::None,
        };
        // 由上往下找，找到就停，這時系統會當成失敗
        let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut search as isize)) };
        search.found
    }

    /// 占滿整個螢幕，包括工作列；沒有指定就用目前的螢幕
    pub fn fill(&self, monitor: Option<Monitor>) {
        if let Some(monitor) = monitor.or_else(|| Monitor::read(self.monitor())) {
            let _ = self.put(monitor.full);
            self.raise();
        }
    }

    /// 取得鍵盤焦點，才收得到 Esc
    pub fn focus(&self) {
        let _ = unsafe { SetForegroundWindow(self.hwnd()) };
    }

    pub fn set_topmost(&self, on: bool) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let place = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = unsafe { SetWindowPos(self.hwnd(), Some(place), 0, 0, 0, 0, flags) };
    }

    /// 移到前面，不搶焦點。沒有置頂時，先置頂再取消，就會停在一般視窗的最前面
    pub fn raise(&self) {
        let keep = topmost(self.hwnd());
        self.set_topmost(true);
        if !keep {
            self.set_topmost(false);
        }
    }

    /// 看得到，而且沒有被其他視窗蓋住
    pub fn is_front(&self) -> bool {
        let hwnd = self.hwnd();
        let Some(own) = bounds(hwnd).filter(|_| self.visible()) else {
            return false;
        };
        // 置頂的視窗本來就會在上面，移到前面也沒有用
        topmost(hwnd)
            || !above(hwnd, |other| {
                let extra = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
                !has_style(other, extra) && bounds(other).is_some_and(|b| overlaps(&own, &b))
            })
    }
}

pub fn topmost(hwnd: HWND) -> bool {
    has_style(hwnd, WS_EX_TOPMOST)
}

fn snapped(hwnd: HWND, dock: &Mutex<Dock>) -> Option<Bounds> {
    let now = bounds(hwnd)?;
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let held = lock(dock).held == Some(now);
    let system = || unsafe { IsZoomed(hwnd).as_bool() || arranged(hwnd) };
    (style & SNAPPABLE.0 != 0 && (held || system())).then_some(now)
}

/// 系統有沒有把視窗貼齊。Windows 10 1903 才有這個函式，所以用查的
fn arranged(hwnd: HWND) -> bool {
    type Ask = unsafe extern "system" fn(HWND) -> BOOL;
    static ASK: std::sync::OnceLock<Option<Ask>> = std::sync::OnceLock::new();
    let ask = ASK.get_or_init(|| unsafe {
        let user32 = GetModuleHandleW(w!("user32.dll")).ok()?;
        let found = GetProcAddress(user32, s!("IsWindowArranged"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            Ask,
        >(found))
    });
    ask.is_some_and(|ask| unsafe { ask(hwnd) }.as_bool())
}

/// 使用者可以在系統設定關掉「貼齊視窗」
fn snapping_allowed() -> bool {
    let mut on = BOOL(1);
    let out = Some((&raw mut on).cast());
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    let read = unsafe { SystemParametersInfoW(SPI_GETWINARRANGING, 0, out, flags) };
    read.is_err() || on.as_bool()
}

/// 從貼齊的位置拖出來，變回原本的大小，滑鼠仍然抓著同一個相對位置
fn pulled_out(from: Bounds, normal: Bounds, (x, y): (i32, i32)) -> Bounds {
    let axis = |at: i32, start: i32, size: u32, next: u32| {
        let part = (at - start) as f64 / size.max(1) as f64;
        at - (part.clamp(0.0, 1.0) * next as f64).round() as i32
    };
    Bounds {
        x: axis(x, from.x, from.width, normal.width),
        y: axis(y, from.y, from.height, normal.height),
        ..normal
    }
}

/// 視窗的這個位置有沒有被其他視窗擋住。滑鼠穿透時問不到系統，所以自己找
pub fn hidden_at(hwnd: HWND, at: POINT) -> bool {
    let mut r = RECT::default();
    above(hwnd, |other| {
        unsafe { GetWindowRect(other, &mut r) }.is_ok()
            && (r.left..r.right).contains(&at.x)
            && (r.top..r.bottom).contains(&at.y)
    })
}

fn has_style(hwnd: HWND, any: WINDOW_EX_STYLE) -> bool {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    style & any.0 != 0
}

/// 視窗邊緣有幾個像素是看不見的，碰到那裡不算蓋住
fn overlaps(a: &Bounds, b: &Bounds) -> bool {
    let shared = |a: i32, a_len: u32, b: i32, b_len: u32| {
        (a + a_len as i32).min(b + b_len as i32) - a.max(b)
    };
    shared(a.x, a.width, b.x, b.width) > 8 && shared(a.y, a.height, b.y, b.height) > 8
}

/// 在這個視窗上面、看得見的視窗裡，有沒有符合條件的
fn above(hwnd: HWND, mut test: impl FnMut(HWND) -> bool) -> bool {
    struct Find<'a> {
        own: HWND,
        test: &'a mut dyn FnMut(HWND) -> bool,
        found: bool,
    }
    unsafe extern "system" fn next(hwnd: HWND, find: LPARAM) -> BOOL {
        let find = &mut *(find.0 as *mut Find);
        if hwnd == find.own {
            return false.into();
        }
        find.found = IsWindowVisible(hwnd).as_bool()
            && !IsIconic(hwnd).as_bool()
            && !has_style(hwnd, WS_EX_TRANSPARENT)
            && (find.test)(hwnd)
            && !cloaked(hwnd);
        (!find.found).into()
    }
    let mut find = Find {
        own: hwnd,
        test: &mut test,
        found: false,
    };
    // 由上往下找，提早停下來時系統會當成失敗
    let _ = unsafe { EnumWindows(Some(next), LPARAM(&raw mut find as isize)) };
    find.found
}

/// 其他程式的全螢幕畫面在歌詞的上面還是下面
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cover {
    None,
    Below,
    Above,
}

struct Search {
    own: HWND,
    /// 已經找過歌詞視窗，之後的都在它下面
    passed: bool,
    /// 自己的卡片，以及桌面和工作列
    skip: [u32; 2],
    screen: Monitor,
    found: Cover,
}

unsafe extern "system" fn look(hwnd: HWND, search: LPARAM) -> BOOL {
    let search = &mut *(search.0 as *mut Search);
    if hwnd == search.own {
        search.passed = true;
        return true.into();
    }
    let mut process = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut process));
    let extra = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
    // 顯示卡和輸入法常駐的透明覆蓋層不算
    let overlay = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    if !IsWindowVisible(hwnd).as_bool()
        || IsIconic(hwnd).as_bool()
        || search.skip.contains(&process)
        || (extra & overlay).0 != 0
        || cloaked(hwnd)
    {
        return true.into();
    }
    let Some(place) = bounds(hwnd) else {
        return true.into();
    };
    if !contains(&place, &search.screen.work) {
        return true.into();
    }
    // 最上面的大視窗決定結果；一般的最大化視窗有標題列
    let style = WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32);
    let framed = IsZoomed(hwnd).as_bool() && style.contains(WS_CAPTION);
    if !framed && contains(&place, &search.screen.full) {
        search.found = if search.passed {
            Cover::Below
        } else {
            Cover::Above
        };
    }
    false.into()
}

/// 在其他虛擬桌面或暫停的市集程式，看起來是顯示中但其實看不到
fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    let out = (&raw mut value).cast();
    let read = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, out, 4) };
    read.is_ok() && value != 0
}

fn contains(outer: &Bounds, inner: &Bounds) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.x + outer.width as i32 >= inner.x + inner.width as i32
        && outer.y + outer.height as i32 >= inner.y + inner.height as i32
}

/// 建立視窗、提示文字和畫動畫用的視窗
unsafe fn build() -> Result<(HWND, HWND, HWND)> {
    let class = w!("lyrisle");
    let instance = GetModuleHandleW(None)?.into();
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: class,
        ..Default::default()
    });
    let hwnd = CreateWindowExW(
        WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        class,
        w!("Lyrisle"),
        WS_POPUP,
        0,
        0,
        400,
        200,
        None,
        None,
        Some(instance),
        None,
    )?;
    // 可以貼齊的視窗，系統會加上陰影和圓角；這裡的外觀都是自己畫的。舊版不認得的會失敗，沒有關係
    let plain = |what, value: i32| {
        let _ = DwmSetWindowAttribute(hwnd, what, (&raw const value).cast(), 4);
    };
    plain(DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED.0);
    plain(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0);
    let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_WIN95_CLASSES,
    });
    let tips = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TRANSPARENT,
        TOOLTIPS_CLASSW,
        None,
        WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
        0,
        0,
        0,
        0,
        Some(hwnd),
        None,
        Some(instance),
        None,
    )?;
    SendMessageW(tips, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(600)));
    let veil = CreateWindowExW(
        WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT,
        w!("STATIC"),
        None,
        WS_POPUP,
        0,
        0,
        1,
        1,
        None,
        None,
        Some(instance),
        None,
    )?;
    SetLayeredWindowAttributes(veil, COLORREF(0), 255, LWA_ALPHA)?;
    Ok((hwnd, tips, veil))
}

fn bounds(hwnd: HWND) -> Option<Bounds> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    (r.right > r.left && r.bottom > r.top).then_some(Bounds {
        x: r.left,
        y: r.top,
        width: (r.right - r.left) as u32,
        height: (r.bottom - r.top) as u32,
    })
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let handled = STATE.with(|s| s.get().and_then(|s| s.handle(hwnd, msg, w, l)));
    handled.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
}

fn point(l: LPARAM) -> POINT {
    POINT {
        x: l.0 as i16 as i32,
        y: (l.0 >> 16) as i16 as i32,
    }
}

impl State {
    fn spot(&self, hwnd: HWND, at: POINT) -> Spot {
        let size = bounds(hwnd).map_or((0, 0), |b| (b.width as i32, b.height as i32));
        lock(&self.hits).at(at.x, at.y, size)
    }

    fn hits(&self) -> Hits {
        lock(&self.hits).clone()
    }

    unsafe fn update_cursor(&self, hwnd: HWND) {
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        if WindowFromPoint(at) != hwnd {
            return;
        }
        let _ = ScreenToClient(hwnd, &mut at);
        let hits = self.hits();
        if hits.idle {
            SetCursor(None);
            return;
        }
        let shape = match self.spot(hwnd, at) {
            Spot::Grip | Spot::Edge(HTTOPLEFT | HTBOTTOMRIGHT) => IDC_SIZENWSE,
            Spot::Edge(HTTOPRIGHT | HTBOTTOMLEFT) => IDC_SIZENESW,
            Spot::Edge(HTLEFT | HTRIGHT) => IDC_SIZEWE,
            Spot::Edge(_) => IDC_SIZENS,
            Spot::Button => IDC_HAND,
            Spot::Bar => IDC_ARROW,
            Spot::Drag if hits.full => IDC_ARROW,
            Spot::Drag => IDC_SIZEALL,
        };
        SetCursor(LoadCursorW(None, shape).ok());
    }

    /// 回傳 None 代表照系統預設處理
    unsafe fn handle(&self, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let mouse = &self.handlers.mouse;
        match msg {
            WM_NCHITTEST => {
                let mut at = point(l);
                let _ = ScreenToClient(hwnd, &mut at);
                // 當成標題列和外框，拖曳、縮放和貼齊就由系統處理
                let hit = match self.spot(hwnd, at) {
                    Spot::Drag => HTCAPTION,
                    Spot::Grip => HTBOTTOMRIGHT,
                    Spot::Edge(edge) => edge,
                    _ => HTCLIENT,
                };
                return Some(LRESULT(hit as isize));
            }
            // 整個視窗都是內容，不留系統的外框
            WM_NCCALCSIZE | WM_NCPAINT => {}
            WM_NCACTIVATE => return Some(DefWindowProcW(hwnd, msg, w, LPARAM(-1))),
            WM_GETMINMAXINFO => {
                let layout = lock(&self.hits).layout;
                let (mut least_w, mut least_h) = min_size(layout);
                // 換版面時大小會比記下的版面先變，只有使用者在拉的時候才照版面限制
                if !lock(&self.dock).dragging {
                    let other = min_size(match layout {
                        Layout::Mincho => Layout::Classic,
                        Layout::Classic => Layout::Mincho,
                    });
                    (least_w, least_h) = (least_w.min(other.0), least_h.min(other.1));
                }
                let scale = GetDpiForWindow(hwnd) as f64 / 96.0;
                let info = &mut *(l.0 as *mut MINMAXINFO);
                info.ptMinTrackSize = POINT {
                    x: (least_w * scale) as i32,
                    y: (least_h * scale) as i32,
                };
            }
            // 沒有標題列的視窗最大化會蓋住工作列，改成只占工作區
            WM_WINDOWPOSCHANGING if IsZoomed(hwnd).as_bool() => {
                let pos = &mut *(l.0 as *mut WINDOWPOS);
                if pos.flags & SWP_NOSIZE != SWP_NOSIZE || pos.flags & SWP_NOMOVE != SWP_NOMOVE {
                    let r = RECT {
                        left: pos.x,
                        top: pos.y,
                        right: pos.x + pos.cx,
                        bottom: pos.y + pos.cy,
                    };
                    let sized = pos.flags & (SWP_NOSIZE | SWP_NOMOVE) == Default::default();
                    let monitor = match sized {
                        true => MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST),
                        false => MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                    };
                    let work = Monitor::read(monitor)?.work;
                    (pos.x, pos.y) = (work.x, work.y);
                    (pos.cx, pos.cy) = (work.width as i32, work.height as i32);
                    pos.flags &= !(SWP_NOSIZE | SWP_NOMOVE);
                }
            }
            // 工作列上沒有按鈕，縮到最小就找不回來了
            WM_SYSCOMMAND if w.0 as u32 & 0xFFF0 == SC_MINIMIZE => {}
            WM_ENTERSIZEMOVE => lock(&self.dock).dragging = true,
            WM_EXITSIZEMOVE => {
                lock(&self.dock).dragging = false;
                let _ = PostMessageW(Some(hwnd), SETTLED, WPARAM(0), LPARAM(0));
            }
            SETTLED => self.settle(hwnd),
            WM_MOUSEACTIVATE if self.hits().passive => {
                return Some(LRESULT(MA_NOACTIVATE as isize))
            }
            WM_SETCURSOR => {
                self.update_cursor(hwnd);
                return Some(LRESULT(1));
            }
            CURSOR_CHANGED => self.update_cursor(hwnd),
            WM_NCLBUTTONDBLCLK if w.0 as u32 == HTCAPTION => (self.handlers.command)("fullscreen"),
            WM_NCLBUTTONDOWN if self.hits().full => {}
            WM_KEYDOWN if w.0 == VK_ESCAPE.0 as usize => (self.handlers.command)("exitFullscreen"),
            // 螢幕拔掉或改了解析度，原本的大小就不對了
            WM_DISPLAYCHANGE => (self.handlers.command)("exitFullscreen"),
            WM_LBUTTONDOWN => {
                let at = point(l);
                SetCapture(hwnd);
                mouse(Mouse::Press(at.x, at.y));
            }
            WM_MOUSEMOVE | WM_NCMOUSEMOVE => {
                mouse(Mouse::Move);
                return None; // 提示文字也要收到
            }
            WM_LBUTTONUP => {
                let at = point(l);
                mouse(Mouse::Release(at.x, at.y));
                let _ = ReleaseCapture();
            }
            WM_CAPTURECHANGED => mouse(Mouse::Cancel),
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let (width, height) = (r.right - r.left, r.bottom - r.top);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                let _ = SetWindowPos(hwnd, None, r.left, r.top, width, height, flags);
            }
            WM_WINDOWPOSCHANGED => {
                // 還沒顯示時的移動是程式自己在定位，不用記
                if IsWindowVisible(hwnd).as_bool() {
                    if let Some(bounds) = bounds(hwnd) {
                        (self.handlers.moved)(bounds);
                        let _ = PostMessageW(Some(hwnd), SETTLED, WPARAM(0), LPARAM(0));
                    }
                }
            }
            WM_CLOSE if self.hits().full => (self.handlers.command)("exitFullscreen"),
            WM_CLOSE => {
                let _ = ShowWindow(hwnd, SW_HIDE);
                (self.handlers.hidden)();
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_APP => {
                let _ = DestroyWindow(hwnd);
            }
            WM_DESTROY => PostQuitMessage(0),
            TIPS_CHANGED => self.update_tips(hwnd),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    /// 停下來了。一般的位置要記住，貼齊的不用，靈動島和全螢幕也不用
    fn settle(&self, hwnd: HWND) {
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
        let shown = unsafe { IsWindowVisible(hwnd).as_bool() };
        let Some(now) = bounds(hwnd).filter(|_| shown && style & SNAPPABLE.0 != 0) else {
            return;
        };
        let snapped = snapped(hwnd, &self.dock).is_some();
        let mut dock = lock(&self.dock);
        if dock.dragging || dock.placing > 0 {
            return;
        }
        let left = dock.held.take_if(|h| *h != now);
        if snapped {
            return;
        }
        let same = |h: Bounds| (h.width, h.height) == (now.width, now.height);
        // 自己放到分割位置的，系統不知道原本多大，拖出來要自己變回去
        if let (true, Some(normal)) = (left.is_some_and(same), dock.normal) {
            drop(dock);
            let mut at = POINT::default();
            let _ = unsafe { GetCursorPos(&mut at) };
            let to = pulled_out(now, normal, (at.x, at.y));
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            let (w, h) = (to.width as i32, to.height as i32);
            let _ = unsafe { SetWindowPos(hwnd, None, to.x, to.y, w, h, flags) };
            return;
        }
        dock.normal = Some(now);
        drop(dock);
        (self.handlers.settled)(now);
    }

    unsafe fn update_tips(&self, hwnd: HWND) {
        let hits = self.hits();
        let tool = |id: usize| TTTOOLINFOW {
            // 最後一個欄位是新版元件才有的，不算進去兩種版本都能用
            cbSize: (size_of::<TTTOOLINFOW>() - size_of::<usize>()) as u32,
            uFlags: TTF_SUBCLASS,
            hwnd,
            uId: id,
            ..Default::default()
        };
        let send = |msg: u32, tool: &TTTOOLINFOW| {
            SendMessageW(
                self.tips,
                msg,
                None,
                Some(LPARAM(tool as *const _ as isize)),
            )
        };
        for id in 0..self.tip_count.replace(hits.buttons.len()) {
            send(TTM_DELTOOLW, &tool(id));
        }
        for (id, (r, text)) in hits.buttons.iter().enumerate() {
            let text = HSTRING::from(text);
            let tool = TTTOOLINFOW {
                rect: RECT {
                    left: r.x as i32,
                    top: r.y as i32,
                    right: (r.x + r.w) as i32,
                    bottom: (r.y + r.h) as i32,
                },
                lpszText: PWSTR(text.as_ptr().cast_mut()),
                ..tool(id)
            };
            send(TTM_ADDTOOLW, &tool);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    pub full: Bounds,
    /// 扣掉工作列
    pub work: Bounds,
    pub scale: f64,
}

impl Monitor {
    fn read(monitor: HMONITOR) -> Option<Self> {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut dpi, mut same) = (96, 0);
        unsafe {
            GetMonitorInfoW(monitor, &mut info).ok().ok()?;
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same).ok()?;
        }
        let area = |r: RECT| Bounds {
            x: r.left,
            y: r.top,
            width: (r.right - r.left) as u32,
            height: (r.bottom - r.top) as u32,
        };
        Some(Self {
            full: area(info.rcMonitor),
            work: area(info.rcWork),
            scale: dpi as f64 / 96.0,
        })
    }

    /// 滑鼠在螢幕邊緣放開時該占哪裡：左右各半、四角各四分之一，上緣是整個工作區
    fn snap(&self, x: i32, y: i32) -> Option<Bounds> {
        let (full, work) = (self.full, self.work);
        let reach = (SNAP_EDGE * self.scale) as i32;
        let left = x < full.x + reach;
        let right = x >= full.x + full.width as i32 - reach;
        if !left && !right {
            return (y < full.y + reach).then_some(work);
        }
        let (w, h) = (work.width / 2, work.height / 2);
        let corner = full.height as i32 / 8;
        let top = y < full.y + corner;
        let bottom = y >= full.y + full.height as i32 - corner;
        Some(Bounds {
            x: if left { work.x } else { work.x + w as i32 },
            y: if bottom { work.y + h as i32 } else { work.y },
            width: if left { w } else { work.width - w },
            height: match (top, bottom) {
                (true, _) => h,
                (_, true) => work.height - h,
                _ => work.height,
            },
        })
    }

    /// 靈動島的視窗，固定在正上方。比島大，島才有空間伸縮；空白的地方滑鼠會穿過去
    pub fn dock(&self) -> Bounds {
        let work = self.work;
        let px = |v: f64| (v * self.scale).round() as u32;
        let width = px(780.0).min(work.width);
        Bounds {
            x: work.x + (work.width - width) as i32 / 2,
            y: work.y,
            width,
            height: px(300.0).min(work.height),
        }
    }

    /// 某個版面的視窗移到這個螢幕後的位置；沒有記過位置就用預設的
    pub fn bring(&self, layout: Layout, saved: Option<Bounds>) -> Bounds {
        let from = |b: &Bounds| {
            let r = RECT {
                left: b.x,
                top: b.y,
                right: b.x + b.width as i32,
                bottom: b.y + b.height as i32,
            };
            Self::read(unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) })
        };
        match saved.and_then(|b| Some((b, from(&b)?))) {
            Some((bounds, from)) if from != *self => moved_to(bounds, &from, self),
            Some((bounds, _)) => bounds,
            None => default_bounds(layout, self.work, self.scale),
        }
    }
}

/// 所有螢幕，由左到右
fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let list = &mut *(list.0 as *mut Vec<Monitor>);
        list.extend(Monitor::read(monitor));
        true.into()
    }
    let mut list: Vec<Monitor> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize)) };
    list.sort_by_key(|m| (m.full.x, m.full.y));
    list
}

pub fn monitor_count() -> usize {
    monitors().len()
}

/// 換到另一個螢幕：看起來一樣大，離兩邊的比例也一樣；放不下就縮小
fn moved_to(window: Bounds, from: &Monitor, to: &Monitor) -> Bounds {
    let zoom = to.scale / from.scale;
    let axis = |at: i32, size: u32, a: i32, a_size: u32, b: i32, b_size: u32| {
        let next = ((size as f64 * zoom).round() as u32).min(b_size);
        let spare = a_size as f64 - size as f64;
        let part = if spare > 0.0 {
            ((at - a) as f64 / spare).clamp(0.0, 1.0)
        } else {
            0.5
        };
        (b + (part * (b_size - next) as f64).round() as i32, next)
    };
    let (w, a, b) = (window, from.work, to.work);
    let (x, width) = axis(w.x, w.width, a.x, a.width, b.x, b.width);
    let (y, height) = axis(w.y, w.height, a.y, a.height, b.y, b.height);
    Bounds {
        x,
        y,
        width,
        height,
    }
}

/// 露出來的部分夠不夠抓得到；視窗本來就很小時，露出一半就算
fn visible(window: &Bounds, area: &Bounds) -> bool {
    let overlap = |a: i32, a_len: u32, b: i32, b_len: u32| {
        (a + a_len as i32).min(b + b_len as i32) - a.max(b)
    };
    overlap(window.x, window.width, area.x, area.width) > (window.width as i32 / 2).min(120)
        && overlap(window.y, window.height, area.y, area.height)
            > (window.height as i32 / 2).min(60)
}

/// 直書放在螢幕右側，橫式放在下方中央
fn default_bounds(layout: Layout, area: Bounds, scale: f64) -> Bounds {
    let (w, h) = (area.width as f64 / scale, area.height as f64 / scale);
    let (width, height, x, y) = match layout {
        Layout::Mincho => {
            let height = (h - MARGIN * 2.0).min(760.0);
            (340.0, height, w - 340.0 - MARGIN, (h - height) / 2.0)
        }
        Layout::Classic => {
            let width = (w - MARGIN).min(900.0);
            (width, 300.0, (w - width) / 2.0, h - 300.0 - MARGIN)
        }
    };
    let px = |v: f64| (v * scale).round();
    Bounds {
        x: area.x + px(x) as i32,
        y: area.y + px(y) as i32,
        width: px(width) as u32,
        height: px(height) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Bounds = Bounds {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };

    #[test]
    fn default_position_is_on_screen_at_any_scale() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for layout in [Layout::Mincho, Layout::Classic] {
                let b = default_bounds(layout, SCREEN, scale);
                assert!(b.x >= 0 && b.y >= 0, "{layout:?} {scale} {b:?}");
                assert!(
                    b.x + b.width as i32 <= 1920 && b.y + b.height as i32 <= 1040,
                    "{layout:?} {scale} {b:?}"
                );
            }
        }
    }

    #[test]
    fn smallest_window_keeps_its_position() {
        // 縮到最小的視窗若被當成看不見，每次開啟都會跳回預設位置
        for layout in [Layout::Mincho, Layout::Classic] {
            let (width, height) = min_size(layout);
            let b = Bounds {
                x: 100,
                y: 100,
                width: width as u32,
                height: height as u32,
            };
            assert!(visible(&b, &SCREEN), "{layout:?}");
            assert!(!visible(&Bounds { x: 1915, ..b }, &SCREEN), "{layout:?}");
        }
    }

    #[test]
    fn window_left_on_an_unplugged_monitor_is_not_visible() {
        let b = Bounds {
            x: 2500,
            y: 100,
            width: 340,
            height: 760,
        };
        assert!(!visible(&b, &SCREEN));
        assert!(visible(&b, &Bounds { x: 1920, ..SCREEN }));
    }

    #[test]
    fn touching_edges_do_not_count_as_covered() {
        // 貼在一起的視窗，看不見的邊框會重疊幾個像素
        let b = |x, width| Bounds {
            x,
            y: 0,
            width,
            height: 300,
        };
        assert!(!overlaps(&b(0, 400), &b(393, 400)));
        assert!(overlaps(&b(0, 400), &b(300, 400)));
        assert!(overlaps(&b(100, 50), &b(0, 400)));
    }

    #[test]
    fn moving_to_another_monitor_keeps_the_window_inside() {
        let monitor = |x, y, width, height, scale| {
            let full = Bounds {
                x,
                y,
                width,
                height,
            };
            Monitor {
                full,
                work: full,
                scale,
            }
        };
        let screens = [
            monitor(0, 0, 2048, 1152, 1.25),
            monitor(2560, -474, 1080, 1920, 1.0),
            monitor(-3840, 0, 3840, 2160, 2.0),
        ];
        let windows = [
            (0.0, 0.0, 300, 500),
            (1.0, 1.0, 900, 300),
            (0.5, 0.2, 1080, 1100), // 比直立的螢幕寬或一樣寬
        ];
        for from in &screens {
            for to in &screens {
                for (px, py, width, height) in windows {
                    let at = |a: i32, room: u32, size: u32, p: f64| {
                        a + ((room - size) as f64 * p) as i32
                    };
                    let b = Bounds {
                        x: at(from.work.x, from.work.width, width, px),
                        y: at(from.work.y, from.work.height, height, py),
                        width,
                        height,
                    };
                    let moved = moved_to(b, from, to);
                    assert!(contains(&to.work, &moved), "{b:?} {to:?} {moved:?}");
                }
            }
        }
        // 移過去再移回來要回到原位
        let b = Bounds {
            x: 100,
            y: 200,
            width: 500,
            height: 300,
        };
        let back = moved_to(
            moved_to(b, &screens[0], &screens[2]),
            &screens[2],
            &screens[0],
        );
        assert!((back.x - b.x).abs() <= 1 && (back.y - b.y).abs() <= 1);
        assert_eq!((back.width, back.height), (b.width, b.height));
    }

    #[test]
    fn dropping_at_the_edge_splits_the_screen() {
        // 左邊有另一個螢幕，工作列在下面
        let full = Bounds {
            x: -1920,
            height: 1080,
            ..SCREEN
        };
        let work = Bounds { x: -1920, ..SCREEN };
        let monitor = Monitor {
            full,
            work,
            scale: 1.0,
        };
        let b = |x, y, width, height| {
            Some(Bounds {
                x,
                y,
                width,
                height,
            })
        };
        assert_eq!(monitor.snap(-1920, 500), b(-1920, 0, 960, 1040));
        assert_eq!(monitor.snap(-1, 500), b(-960, 0, 960, 1040));
        assert_eq!(monitor.snap(-1920, 0), b(-1920, 0, 960, 520));
        assert_eq!(monitor.snap(-1, 1079), b(-960, 520, 960, 520));
        assert_eq!(monitor.snap(-900, 0), Some(work));
        assert_eq!(monitor.snap(-900, 1079), None);
        assert_eq!(monitor.snap(-900, 500), None);
    }

    #[test]
    fn pulling_out_keeps_the_mouse_on_the_window() {
        let half = Bounds {
            width: 960,
            ..SCREEN
        };
        let normal = Bounds {
            x: 700,
            y: 700,
            width: 340,
            height: 300,
        };
        for at in [(0, 0), (480, 520), (959, 1039)] {
            let b = pulled_out(half, normal, at);
            assert_eq!((b.width, b.height), (340, 300));
            assert!((b.x..=b.x + 340).contains(&at.0) && (b.y..=b.y + 300).contains(&at.1));
        }
    }

    #[test]
    fn edges_resize_and_the_middle_drags() {
        let size = (400, 200);
        let hits = Hits {
            edge: 6.0,
            ..Default::default()
        };
        assert_eq!(hits.at(200, 100, size), Spot::Drag);
        assert_eq!(hits.at(2, 100, size), Spot::Edge(HTLEFT));
        assert_eq!(hits.at(399, 100, size), Spot::Edge(HTRIGHT));
        assert_eq!(hits.at(200, 0, size), Spot::Edge(HTTOP));
        assert_eq!(hits.at(200, 199, size), Spot::Edge(HTBOTTOM));
        assert_eq!(hits.at(10, 2, size), Spot::Edge(HTTOPLEFT));
        assert_eq!(hits.at(399, 190, size), Spot::Edge(HTBOTTOMRIGHT));
        // 靈動島和全螢幕不能縮放
        assert_eq!(Hits::default().at(2, 100, size), Spot::Drag);
    }

    /// 用滑鼠拖到螢幕邊緣要能和其他視窗分割。會動到滑鼠，大約十五秒，所以平常不跑：
    /// cargo test --lib real_snap -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_snap() {
        use std::time::Duration;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
            MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
            MOUSEEVENTF_RIGHTUP, MOUSEINPUT, MOUSE_EVENT_FLAGS,
        };
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let mouse = |flags: MOUSE_EVENT_FLAGS| unsafe {
            let mi = MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            };
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 { mi },
            };
            SendInput(&[input], size_of::<INPUT>() as i32);
        };
        // 貼齊後系統會問另一邊要放什麼，按 Esc 關掉
        let escape = || unsafe {
            for flags in [Default::default(), KEYEVENTF_KEYUP] {
                let ki = KEYBDINPUT {
                    wVk: VK_ESCAPE,
                    dwFlags: flags,
                    ..Default::default()
                };
                let input = INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 { ki },
                };
                SendInput(&[input], size_of::<INPUT>() as i32);
            }
        };
        let drag_with = |down, up, from: (i32, i32), to: (i32, i32)| unsafe {
            SetCursorPos(from.0, from.1).unwrap();
            wait(60);
            mouse(down);
            wait(60);
            for i in 1..=20 {
                let at = |a: i32, b: i32| a + (b - a) * i / 20;
                SetCursorPos(at(from.0, to.0), at(from.1, to.1)).unwrap();
                mouse(MOUSEEVENTF_MOVE);
                wait(12);
            }
            wait(250);
            mouse(up);
            wait(700);
        };
        let drag = |from, to| drag_with(MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, from, to);
        let right_drag = |from, to| drag_with(MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, from, to);
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let (sender, settled) = mpsc::channel();
        let window = Window::create(move || Handlers {
            mouse: Box::new(|_| {}),
            command: Box::new(|_| {}),
            moved: Box::new(|_| {}),
            settled: Box::new(move |b| sender.send(b).unwrap_or_default()),
            hidden: Box::new(|| {}),
        })
        .unwrap();
        window.place(Layout::Classic, None).unwrap();
        window.set_snappable(true);
        window.show();
        wait(300);
        let monitor = window.here().unwrap();
        let (full, work) = (monitor.full, monitor.work);
        let start = window.bounds().unwrap();
        assert_eq!(settled.try_iter().last(), Some(start));
        let middle = |b: Bounds| (b.x + b.width as i32 / 2, b.y + b.height as i32 / 2);
        let size = |b: Bounds| (b.width, b.height);
        let center = middle(full);

        // 左鍵拖到左邊：系統貼齊，位置不記
        drag(middle(start), (full.x, center.1));
        escape();
        wait(300);
        let half = window.bounds().unwrap();
        println!("工作區 {work:?}\n系統貼齊 {half:?}");
        assert!(arranged(window.hwnd()), "系統沒有貼齊");
        assert_eq!((half.x, half.y, half.height), (work.x, work.y, work.height));
        assert!(half.width < work.width);
        assert_eq!(window.snapped(), Some(half));
        assert_eq!(settled.try_iter().last(), None, "貼齊的位置不能記");

        // 隱藏再顯示要留在原地
        window.hide();
        window.show();
        wait(300);
        assert_eq!(window.bounds(), Some(half));
        window.put(half).unwrap();
        assert!(arranged(window.hwnd()), "放回原位不能取消貼齊");

        // 拖出來變回原本的大小
        drag(middle(half), center);
        let out = window.bounds().unwrap();
        assert_eq!(size(out), size(start));
        assert_eq!(window.snapped(), None);
        assert_eq!(settled.try_iter().last(), Some(out));

        // 右鍵拖到右邊，再用左鍵拖出來
        crate::drag::watch(window.clone());
        wait(300);
        let right_edge = (full.x + full.width as i32 - 1, center.1);
        right_drag(middle(out), right_edge);
        let right = window.bounds().unwrap();
        println!("右鍵貼齊 {right:?}");
        assert_eq!(Some(right), monitor.snap(right_edge.0, right_edge.1));
        assert_eq!(window.snapped(), Some(right));
        assert_eq!(settled.try_iter().last(), None, "貼齊的位置不能記");
        drag(middle(right), center);
        let out = window.bounds().unwrap();
        assert_eq!(size(out), size(start));
        assert_eq!(window.snapped(), None);
        assert_eq!(settled.try_iter().last(), Some(out));

        // 右鍵拖到左邊，再用右鍵拖出來
        right_drag(middle(out), (full.x, center.1));
        let left = window.snapped().expect("右鍵沒有貼齊左邊");
        right_drag(middle(left), center);
        assert_eq!(size(window.bounds().unwrap()), size(start));
        assert_eq!(window.snapped(), None);

        // 從全螢幕回到分割的位置
        settled.try_iter().last();
        window.set_snappable(false);
        window.put(full).unwrap();
        window.hold_at(Some(left));
        window.put(left).unwrap();
        window.set_snappable(true);
        wait(300);
        assert_eq!(window.snapped(), Some(left));
        assert_eq!(settled.try_iter().last(), None, "回到分割的位置也不能記");
        drag(middle(left), center);
        assert_eq!(size(window.bounds().unwrap()), size(start));

        // 從邊緣縮放
        let now = window.bounds().unwrap();
        window.set_hits(Hits {
            edge: 6.0 * window.scale(),
            layout: Layout::Classic,
            ..Default::default()
        });
        let edge = (now.x + 1, middle(now).1);
        drag(edge, (edge.0 + 60, edge.1));
        let narrow = window.bounds().unwrap();
        println!("從左邊縮小 {now:?} → {narrow:?}");
        assert!((now.width - narrow.width).abs_diff(60) < 12);
        assert_eq!(narrow.x + narrow.width as i32, now.x + now.width as i32);

        // 拖到上緣最大化，不蓋住工作列
        drag(middle(narrow), (center.0, full.y));
        escape();
        wait(300);
        println!("上緣 {:?}", window.bounds());
        assert_eq!(window.bounds(), Some(work));
        assert_eq!(window.snapped(), Some(work));

        // 全螢幕要占滿，而且不能再貼齊
        window.set_snappable(false);
        window.put(full).unwrap();
        assert_eq!(window.bounds(), Some(full));
        assert_eq!(window.snapped(), None);
        let dock = monitor.dock();
        window.put(dock).unwrap();
        assert_eq!(window.bounds(), Some(dock));
        window.close();
    }
}
