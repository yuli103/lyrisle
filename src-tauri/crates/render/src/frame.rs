//! 自己畫的視窗共用的部分：每個視窗有自己的執行緒，用計時器重畫；
//! 這樣拖曳視窗時動畫也不會停。

use crate::{
    capture::Capture,
    painter::Painter,
    tactical::{self, Skin},
};
use std::{cell::RefCell, sync::mpsc, thread::JoinHandle};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, ScreenToClient, HMONITOR, MONITORINFO,
            MONITOR_DEFAULTTONEAREST,
        },
        System::{
            Com::{CoInitializeEx, COINIT_MULTITHREADED},
            LibraryLoader::GetModuleHandleW,
        },
        UI::{
            HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            WindowsAndMessaging::*,
        },
    },
};

pub(crate) trait Content {
    /// 時間到了，看看要不要重畫。畫不出來時視窗會關掉，不要留一個按不到的空白視窗
    fn step(&mut self) -> Result<()>;
    /// 回傳 None 代表照系統預設處理
    unsafe fn handle(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT>;
}

thread_local! {
    static STATE: RefCell<Option<Box<dyn Content>>> = const { RefCell::new(None) };
}

/// name 是視窗類別的名稱。main 代表顯示在工作列，focus 代表一開始就取得焦點
pub(crate) fn open<C: Content + 'static>(
    name: &'static str,
    main: bool,
    focus: bool,
    make: impl FnOnce(HWND) -> Result<C> + Send + 'static,
) -> Result<(isize, JoinHandle<()>)> {
    let (sender, opened) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let made = build(name, main).and_then(|hwnd| {
                let content = make(hwnd);
                if content.is_err() {
                    let _ = DestroyWindow(hwnd);
                }
                Ok((hwnd, content?))
            });
            let hwnd = match made {
                Ok((hwnd, content)) => {
                    STATE.set(Some(Box::new(content)));
                    hwnd
                }
                Err(e) => return drop(sender.send(Err(e))),
            };
            let _ = sender.send(Ok(hwnd.0 as isize));
            tick();
            let _ = ShowWindow(hwnd, if focus { SW_SHOW } else { SW_SHOWNOACTIVATE });
            if focus {
                let _ = SetForegroundWindow(hwnd);
            }
            SetTimer(Some(hwnd), 1, 15, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                // 打字要靠它把按鍵變成字
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            STATE.set(None);
        })
        .expect("無法建立視窗的執行緒");
    let hwnd = opened.recv().expect("視窗的執行緒意外結束")?;
    Ok((hwnd, thread))
}

fn tick() {
    STATE.with(|s| {
        let Ok(mut content) = s.try_borrow_mut() else {
            return;
        };
        let Some(content) = content.as_mut() else {
            return;
        };
        if let Err(e) = content.step() {
            eprintln!("視窗繪製失敗：{e}");
            unsafe { PostQuitMessage(1) };
        }
    });
}

unsafe fn build(name: &str, main: bool) -> Result<HWND> {
    let class = HSTRING::from(format!("lyrisle-{name}"));
    let instance = GetModuleHandleW(None)?.into();
    // 工作列要用的圖示：安裝程式的是 1 號，主程式的由 Tauri 編成 32512 號
    let icon = |id: u16| LoadIconW(Some(instance), PCWSTR(id as usize as _));
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: PCWSTR(class.as_ptr()),
        hIcon: icon(1).or_else(|_| icon(32512)).unwrap_or_default(),
        ..Default::default()
    });
    let kind = if main {
        WS_EX_APPWINDOW
    } else {
        WS_EX_TOOLWINDOW
    };
    CreateWindowExW(
        WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | kind,
        &class,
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
    )
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            tick();
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    // 移動自己的視窗時會再進來一次，那時照系統預設處理就好
    let handled = STATE.with(|s| {
        let mut content = s.try_borrow_mut().ok()?;
        content.as_mut()?.handle(msg, w, l)
    });
    handled.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
}

/// 滑鼠在視窗裡的位置；被別的視窗擋住時是 None
pub(crate) fn cursor(hwnd: HWND) -> Option<POINT> {
    let mut at = POINT::default();
    unsafe {
        GetCursorPos(&mut at).ok()?;
        if WindowFromPoint(at) != hwnd {
            return None;
        }
        ScreenToClient(hwnd, &mut at).ok().ok()?;
    }
    Some(at)
}

/// 視窗後面的桌面，給玻璃面板用
pub(crate) struct Behind {
    hwnd: HWND,
    capture: Option<Capture>,
    /// 擷取不到就用一般的底色，不再試
    off: bool,
    /// 戰術介面不透明，不用擷取，截圖也拍得到
    solid: bool,
}

impl Behind {
    pub fn new(hwnd: HWND) -> Self {
        let mut behind = Self {
            hwnd,
            capture: None,
            off: false,
            solid: true,
        };
        if tactical::skin() != Skin::Tactical {
            behind.open();
        }
        behind
    }

    /// 改成透出後面的桌面
    fn open(&mut self) {
        self.solid = false;
        // 截得到自己的話畫面會無限重疊
        let hidden = unsafe { SetWindowDisplayAffinity(self.hwnd, WDA_EXCLUDEFROMCAPTURE) };
        self.off = hidden.is_err();
    }

    /// 還在等第一張畫面
    pub fn waiting(&self) -> bool {
        !self.solid && !self.off && self.capture.as_ref().is_none_or(|c| c.empty())
    }

    /// 回傳玻璃有沒有東西可以看、和上次比有沒有變
    pub fn look(&mut self, painter: &mut Painter, r: &RECT) -> Result<(bool, bool)> {
        // 在設定裡換了樣子
        if self.solid != (tactical::skin() == Skin::Tactical) {
            if self.solid {
                self.open();
            } else {
                self.solid = true;
                self.capture = None;
                let _ = unsafe { SetWindowDisplayAffinity(self.hwnd, WDA_NONE) };
            }
        }
        if self.solid || self.off {
            return Ok((false, false));
        }
        let monitor = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
        if self.capture.as_ref().is_none_or(|c| c.monitor != monitor) {
            self.capture = Capture::new(&painter.gpu, monitor, true, || {})
                .map_err(|e| eprintln!("擷取不到後面的畫面，用一般的底色：{e}"))
                .ok();
            if self.capture.is_none() {
                self.off = true;
                let _ = unsafe { SetWindowDisplayAffinity(self.hwnd, WDA_NONE) };
                return Ok((false, false));
            }
        }
        let Some(capture) = &mut self.capture else {
            return Ok((false, false));
        };
        capture.update();
        let Some(screen) = capture.screen()? else {
            return Ok((false, false));
        };
        let at = (r.left - capture.origin.0, r.top - capture.origin.1);
        let size = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        Ok((true, painter.glass.look_behind(&screen, at, size)?))
    }
}

/// 滑鼠訊息附的位置
pub(crate) fn point(l: LPARAM) -> POINT {
    POINT {
        x: l.0 as i16 as i32,
        y: (l.0 >> 16) as i16 as i32,
    }
}

/// 螢幕扣掉工作列之後的範圍
pub(crate) fn work_area(monitor: HMONITOR) -> Result<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(monitor, &mut info).ok()? };
    Ok(info.rcWork)
}
