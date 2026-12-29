//! 原生繪製：文字排版、折射玻璃、桌面擷取、訊息卡片與設定視窗。程式和安裝程式共用。

pub mod capture;
pub mod card;
mod field;
pub mod fonts;
mod frame;
pub mod glass;
pub mod lang;
pub mod menu;
pub mod painter;
pub mod panel;
pub mod surface;
pub mod tactical;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod text;
pub mod tween;

use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{
                D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
            },
        },
    },
};

#[derive(Clone)]
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
}

impl Gpu {
    pub fn new() -> Result<Self> {
        Self::with(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| Self::software())
    }

    /// 不靠顯示卡，結果在每台電腦上都一樣，測試用
    pub fn software() -> Result<Self> {
        Self::with(D3D_DRIVER_TYPE_WARP)
    }

    fn with(driver: D3D_DRIVER_TYPE) -> Result<Self> {
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let (device, context): (ID3D11Device, ID3D11DeviceContext) =
            (device.unwrap(), context.unwrap());
        // 擷取會在系統的執行緒上用到同一個裝置
        let _ = unsafe {
            context
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true)
        };
        Ok(Self { device, context })
    }
}
