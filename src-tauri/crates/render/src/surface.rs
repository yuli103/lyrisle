//! 把畫好的圖放到視窗上，支援逐點透明。

use super::Gpu;
use windows::{
    core::{IUnknown, Interface, Result},
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct3D11::ID3D11Texture2D,
            DirectComposition::{
                DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget,
                IDCompositionVisual,
            },
            Dxgi::{Common::*, *},
        },
    },
};

pub struct Surface {
    gpu: Gpu,
    size: (u32, u32),
    chain: IDXGISwapChain1,
    device: IDCompositionDevice,
    visual: IDCompositionVisual,
    _target: IDCompositionTarget,
}

impl Surface {
    /// 一個視窗只能有一個，要重建時先放掉舊的
    pub fn new(gpu: &Gpu, hwnd: HWND, size: (u32, u32)) -> Result<Self> {
        let device = unsafe { DCompositionCreateDevice(&gpu.device.cast::<IDXGIDevice>()?)? };
        let surface = Self::on(gpu, device, hwnd, size)?;
        unsafe {
            surface.visual.SetContent(&surface.chain)?;
            surface.device.Commit()?;
        }
        Ok(surface)
    }

    /// 給另一個視窗用的，先不顯示；和自己同一個裝置，才能用 take_over 同時交換
    pub fn beside(&self, hwnd: HWND, size: (u32, u32)) -> Result<Self> {
        Self::on(&self.gpu, self.device.clone(), hwnd, size)
    }

    /// 換自己顯示，other 同時清空。兩邊在同一張畫面生效，不會有一瞬間兩個都在（半透明的
    /// 底色疊起來會變深）或都不在。自己要先畫好；回傳時已經換好了
    pub fn take_over(&self, other: &Surface) -> Result<()> {
        unsafe {
            other.visual.SetContent(None::<&IUnknown>)?;
            self.visual.SetContent(&self.chain)?;
            self.device.Commit()?;
            self.device.WaitForCommitCompletion()
        }
    }

    fn on(gpu: &Gpu, device: IDCompositionDevice, hwnd: HWND, size: (u32, u32)) -> Result<Self> {
        unsafe {
            let dxgi: IDXGIDevice = gpu.device.cast()?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForComposition(
                &gpu.device,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.0,
                    Height: size.1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None,
            )?;
            let target = device.CreateTargetForHwnd(hwnd, true)?;
            let visual = device.CreateVisual()?;
            target.SetRoot(&visual)?;
            device.Commit()?;
            Ok(Self {
                gpu: gpu.clone(),
                size,
                chain,
                device,
                visual,
                _target: target,
            })
        }
    }

    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        if size == self.size {
            return Ok(());
        }
        unsafe {
            // 還有東西指著舊的圖時不能改大小
            self.gpu.context.ClearState();
            self.gpu.context.Flush();
            self.chain.ResizeBuffers(
                0,
                size.0,
                size.1,
                DXGI_FORMAT_UNKNOWN,
                DXGI_SWAP_CHAIN_FLAG(0),
            )?;
        }
        self.size = size;
        Ok(())
    }

    pub fn target(&self) -> Result<ID3D11Texture2D> {
        unsafe { self.chain.GetBuffer(0) }
    }

    pub fn present(&self) -> Result<()> {
        unsafe { self.chain.Present(1, DXGI_PRESENT(0)).ok() }
    }
}
