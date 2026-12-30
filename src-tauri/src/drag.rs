//! 按住滑鼠右鍵拖動視窗。
//!
//! 鎖定時滑鼠會穿透，視窗本身收不到任何事件，所以改用系統層級的滑鼠掛鉤。
//! 沒有拖動就放開時，把右鍵補送給後面的視窗，原本的右鍵選單才不會失效。

use crate::window::{self, Window};
use std::{
    cell::{Cell, OnceCell},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Dwm::DwmFlush,
    UI::{
        HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
            MOUSEINPUT, MOUSE_EVENT_FLAGS,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, GetWindowRect, IsWindowVisible, PostMessageW,
            SetWindowPos, SetWindowsHookExW, HC_ACTION, MSG, MSLLHOOKSTRUCT, SWP_NOACTIVATE,
            SWP_NOSIZE, SWP_NOZORDER, WH_MOUSE_LL, WM_APP, WM_MOUSEMOVE, WM_RBUTTONDOWN,
            WM_RBUTTONUP,
        },
    },
};

/// 手抖幾個像素不算拖動
const THRESHOLD: i32 = 3;
/// 占滿螢幕時不能拖
static PAUSED: AtomicBool = AtomicBool::new(false);

pub fn pause(on: bool) {
    PAUSED.store(on, Ordering::Release);
}

/// 沒有置頂時，被其他視窗蓋住的地方不能攔它們的右鍵
fn on_top(hwnd: HWND, at: POINT) -> bool {
    window::topmost(hwnd) || !window::hidden_at(hwnd, at)
}

/// 標記自己補送的右鍵，掛鉤看到就放行
const REPLAY: usize = 0x4C59_5249;

thread_local! {
    static TARGET: Cell<HWND> = Cell::default();
    static MOVES: OnceCell<mpsc::Sender<Step>> = const { OnceCell::new() };
    static GESTURE: Cell<Option<Gesture>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Gesture {
    start: (i32, i32),
    origin: (i32, i32),
    moved: bool,
}

/// 交給另一條執行緒做的一步
struct Step {
    to: (i32, i32),
    /// 放開時滑鼠在哪裡；還在拖就是 None
    dropped: Option<(i32, i32)>,
}

impl Gesture {
    /// 視窗該移到哪裡；還不算拖動時回傳 None
    fn drag_to(&mut self, x: i32, y: i32) -> Option<(i32, i32)> {
        let (dx, dy) = (x - self.start.0, y - self.start.1);
        self.moved |= dx.abs() > THRESHOLD || dy.abs() > THRESHOLD;
        self.moved
            .then_some((self.origin.0 + dx, self.origin.1 + dy))
    }
}

/// 掛鉤要在有訊息迴圈的執行緒上，獨立一條才不會被畫面卡住而拖慢整個系統的滑鼠
pub fn watch(window: Window) {
    std::thread::Builder::new()
        .name("drag".into())
        .spawn(move || {
            TARGET.set(window.hwnd());
            MOVES.with(|moves| moves.set(spawn_mover(window))).unwrap();
            let _hook = match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0) } {
                Ok(hook) => hook,
                Err(e) => return eprintln!("右鍵拖動無法使用：{e}"),
            };
            let mut msg = MSG::default();
            while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                if msg.message == WM_APP {
                    replay_click();
                }
            }
        })
        .expect("無法建立右鍵拖動執行緒");
}

/// 滑鼠每秒可能回報上千次，每次都搬視窗會排隊，看起來就是跟不上。
/// 所以只搬到最新的位置，而且搬完、畫面更新後才搬下一次
fn spawn_mover(window: Window) -> mpsc::Sender<Step> {
    let (sender, moves) = mpsc::channel::<Step>();
    std::thread::spawn(move || {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // 從貼齊的位置拖出來會變回原本的大小，左上角要跟著修正
        let mut shift = None;
        while let Ok(mut step) = moves.recv() {
            // 放開的那一步不能跳過
            while step.dropped.is_none() {
                match moves.try_recv() {
                    Ok(next) => step = next,
                    Err(_) => break,
                }
            }
            let (dx, dy) = *shift.get_or_insert_with(|| window.grab());
            let (x, y) = (step.to.0 + dx, step.to.1 + dy);
            unsafe {
                let _ = SetWindowPos(window.hwnd(), None, x, y, 0, 0, flags);
                let _ = DwmFlush();
            }
            if let Some((x, y)) = step.dropped {
                window.drop_at(x, y);
                shift = None;
            }
        }
    });
    sender
}

unsafe extern "system" fn hook(code: i32, event: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(data.0 as *const MSLLHOOKSTRUCT);
        if info.dwExtraInfo != REPLAY && handle(event.0 as u32, info.pt) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, event, data)
}

/// 回傳 true 代表攔下這個事件，不傳給其他視窗
fn handle(event: u32, at: POINT) -> bool {
    let hwnd = TARGET.get();
    match event {
        WM_RBUTTONDOWN => {
            let mut r = RECT::default();
            let inside = !PAUSED.load(Ordering::Acquire)
                && unsafe {
                    IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut r).is_ok()
                }
                && (r.left..r.right).contains(&at.x)
                && (r.top..r.bottom).contains(&at.y)
                && on_top(hwnd, at);
            GESTURE.set(inside.then_some(Gesture {
                start: (at.x, at.y),
                origin: (r.left, r.top),
                moved: false,
            }));
            inside
        }
        WM_MOUSEMOVE => {
            if let Some(mut gesture) = GESTURE.get() {
                if let Some(position) = gesture.drag_to(at.x, at.y) {
                    send(position, None);
                }
                GESTURE.set(Some(gesture));
            }
            false
        }
        WM_RBUTTONUP => {
            let Some(mut gesture) = GESTURE.take() else {
                return false;
            };
            if let Some(position) = gesture.drag_to(at.x, at.y) {
                send(position, Some((at.x, at.y)));
            } else {
                // 掛鉤要盡快返回，補送留給訊息迴圈做
                let _ = unsafe { PostMessageW(None, WM_APP, WPARAM(0), LPARAM(0)) };
            }
            true
        }
        _ => false,
    }
}

fn send(to: (i32, i32), dropped: Option<(i32, i32)>) {
    MOVES.with(|moves| moves.get().map(|m| m.send(Step { to, dropped })));
}

fn replay_click() {
    let input = |flags: MOUSE_EVENT_FLAGS| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                dwExtraInfo: REPLAY,
                ..Default::default()
            },
        },
    };
    let click = [input(MOUSEEVENTF_RIGHTDOWN), input(MOUSEEVENTF_RIGHTUP)];
    unsafe { SendInput(&click, size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shaky_right_click_is_not_a_drag() {
        // 誤判成拖動的話，後面視窗的右鍵選單就打不開
        let mut g = Gesture {
            start: (100, 100),
            origin: (40, 60),
            moved: false,
        };
        assert_eq!(g.drag_to(103, 98), None);
        assert!(!g.moved);
        assert_eq!(g.drag_to(120, 90), Some((60, 50)));
        // 拖出去再拖回原點仍然是拖動，放開時不能跳出選單
        assert_eq!(g.drag_to(100, 100), Some((40, 60)));
        assert!(g.moved);
    }
}
