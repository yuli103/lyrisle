//! 擷取歌詞後面的螢幕畫面。畫面只留在顯示卡裡，不存檔也不外傳。

use super::Gpu;
use windows::{
    core::{factory, Interface, Result},
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Graphics::{
            Direct3D11::ID3D11Texture2D,
            Dxgi::IDXGIDevice,
            Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO},
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
    },
};

/// 每秒最多 60 張，單位是 100 奈秒
const INTERVAL: i64 = 10_000_000 / 60;

pub struct Capture {
    pub monitor: HMONITOR,
    /// 螢幕左上角在整個桌面上的位置
    pub origin: (i32, i32),
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// 留著最後一張：視窗移動但後面沒變時，系統不會給新的畫面
    last: Option<Direct3D11CaptureFrame>,
}

impl Capture {
    /// 有新畫面時呼叫 on_frame，可能在別的執行緒上
    /// clean：去不掉系統加的黃框就不擷取（Windows 10）
    pub fn new(
        gpu: &Gpu,
        monitor: HMONITOR,
        clean: bool,
        on_frame: impl Fn() + Send + 'static,
    ) -> Result<Self> {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetMonitorInfoW(monitor, &mut info).ok()? };
        let item: GraphicsCaptureItem = unsafe {
            factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?
                .CreateForMonitor(monitor)?
        };
        let device: IDirect3DDevice = unsafe {
            CreateDirect3D11DeviceFromDXGIDevice(&gpu.device.cast::<IDXGIDevice>()?)?.cast()?
        };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            item.Size()?,
        )?;
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            on_frame();
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        // 舊版 Windows 沒有這幾項；少了只是多一圈黃框或多更新幾次，仍然可以用
        let borderless = session.SetIsBorderRequired(false);
        if clean {
            borderless?;
        }
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetMinUpdateInterval(TimeSpan { Duration: INTERVAL });
        session.StartCapture()?;
        Ok(Self {
            monitor,
            origin: (info.rcMonitor.left, info.rcMonitor.top),
            pool,
            session,
            last: None,
        })
    }

    /// 換成最新的畫面，回傳有沒有變
    pub fn update(&mut self) -> bool {
        let mut changed = false;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(old) = self.last.replace(frame) {
                let _ = old.Close();
            }
            changed = true;
        }
        changed
    }

    pub fn empty(&self) -> bool {
        self.last.is_none()
    }

    pub fn screen(&self) -> Result<Option<ID3D11Texture2D>> {
        let Some(frame) = &self.last else {
            return Ok(None);
        };
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        unsafe { access.GetInterface().map(Some) }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(frame) = self.last.take() {
            let _ = frame.Close();
        }
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
