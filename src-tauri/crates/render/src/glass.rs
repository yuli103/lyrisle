//! 用顯示卡畫歌詞：折射後面畫面的玻璃，或有描邊和陰影的一般樣式。

use super::{
    text::{Shape, REACH},
    Gpu,
};
use windows::{
    core::{s, Error, Result},
    Win32::{
        Foundation::E_FAIL,
        Graphics::{
            Direct3D::{Fxc::D3DCompile, ID3DBlob, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP},
            Direct3D11::*,
            Dxgi::Common::*,
        },
    },
};

const SOURCE: &str = include_str!("glass.hlsl");
/// 折射會看到視窗外一點點的畫面
const MARGIN: i32 = 64;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Uniforms {
    rect: [f32; 4],
    view: [f32; 2],
    ground: [f32; 2],
    valid: [f32; 4],
    tint: [f32; 4],
    em: f32,
    progress: f32,
    margin: f32,
    reach: f32,
    grid: [f32; 2],
    dim: f32,
    stroke: f32,
    clip: [f32; 4],
    fade: [f32; 4],
    panel: [f32; 4],
    shadow: f32,
    wave: [f32; 2],
    upright: f32,
    blur: f32,
    rest: [f32; 3],
}

/// 已經放進顯示卡的一句歌詞
pub struct Line {
    field: ID3D11ShaderResourceView,
    order: ID3D11ShaderResourceView,
    pub width: f32,
    pub height: f32,
    em: f32,
    vertical: bool,
    grid: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub glass: bool,
    pub color: [f32; 3],
    pub opacity: f32,
    /// 唱到第幾個字
    pub progress: f32,
    /// 前緣的水波：流到哪裡（弧度）、起伏幾個字
    pub wave: [f32; 2],
    pub scale: f32,
    /// 只畫這個範圍（左、上、右、下），以及四邊各淡出多寬
    pub clip: [f32; 4],
    pub fade: [f32; 4],
    /// 字後面的底色與深淺
    pub ground: [f32; 3],
    pub panel: f32,
    /// 以下只有一般樣式用到：還沒唱的字要暗多少、描邊寬度、陰影濃度
    pub dim: f32,
    pub stroke: f32,
    pub shadow: f32,
    /// 整句有多模糊，以字級為單位；0 是清楚的
    pub blur: f32,
}

impl Default for Paint {
    fn default() -> Self {
        Self {
            glass: false,
            color: [1.0; 3],
            opacity: 1.0,
            progress: 0.0,
            wave: [0.0; 2],
            scale: 1.0,
            clip: [0.0, 0.0, f32::MAX, f32::MAX],
            fade: [0.0; 4],
            ground: [0.0; 3],
            panel: 0.0,
            dim: 0.0,
            stroke: 0.06,
            shadow: 0.6,
            blur: 0.0,
        }
    }
}

struct Ground {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    size: (u32, u32),
    valid: [f32; 4],
    /// 縮小後讀回來的畫面，用來判斷有沒有變
    copy: ID3D11Texture2D,
    seen: Vec<u8>,
}

/// 用縮小成幾分之一（2 的次方）的畫面判斷有沒有變
const GLANCE: u32 = 2;

pub struct Glass {
    gpu: Gpu,
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    plain: ID3D11PixelShader,
    slab: ID3D11PixelShader,
    uniforms: ID3D11Buffer,
    smooth: ID3D11SamplerState,
    blend: ID3D11BlendState,
    ground: Option<Ground>,
    view: (u32, u32),
}

impl Glass {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let device = &gpu.device;
        let (mut vertex, mut pixel, mut plain, mut slab) = (None, None, None, None);
        let mut uniforms = None;
        let (mut smooth, mut blend) = (None, None);
        unsafe {
            device.CreateVertexShader(
                &compile(s!("vertex"), s!("vs_5_0"))?,
                None,
                Some(&mut vertex),
            )?;
            device.CreatePixelShader(
                &compile(s!("pixel"), s!("ps_5_0"))?,
                None,
                Some(&mut pixel),
            )?;
            device.CreatePixelShader(
                &compile(s!("plain"), s!("ps_5_0"))?,
                None,
                Some(&mut plain),
            )?;
            device.CreatePixelShader(&compile(s!("slab"), s!("ps_5_0"))?, None, Some(&mut slab))?;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Uniforms>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut uniforms),
            )?;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: D3D11_FLOAT32_MAX,
                    ..Default::default()
                },
                Some(&mut smooth),
            )?;
            let mut desc = D3D11_BLEND_DESC::default();
            desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            device.CreateBlendState(&desc, Some(&mut blend))?;
        }
        Ok(Self {
            gpu: gpu.clone(),
            vertex: vertex.unwrap(),
            pixel: pixel.unwrap(),
            plain: plain.unwrap(),
            slab: slab.unwrap(),
            uniforms: uniforms.unwrap(),
            smooth: smooth.unwrap(),
            blend: blend.unwrap(),
            ground: None,
            view: (0, 0),
        })
    }

    pub fn line(&self, shape: &Shape, vertical: bool) -> Result<Line> {
        let size = (shape.columns, shape.rows);
        let order = unsafe {
            std::slice::from_raw_parts(shape.order.as_ptr().cast::<u8>(), shape.order.len() * 4)
        };
        Ok(Line {
            field: self.upload(size, DXGI_FORMAT_R8G8B8A8_UNORM, &shape.field)?,
            order: self.upload(size, DXGI_FORMAT_R32_FLOAT, order)?,
            width: shape.width as f32,
            height: shape.height as f32,
            em: shape.em,
            vertical,
            grid: [shape.columns as f32, shape.rows as f32],
        })
    }

    /// 兩種格式都是每點四個位元組
    fn upload(
        &self,
        (width, height): (u32, u32),
        format: DXGI_FORMAT,
        data: &[u8],
    ) -> Result<ID3D11ShaderResourceView> {
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: data.as_ptr().cast(),
            SysMemPitch: width * 4,
            SysMemSlicePitch: 0,
        };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: SINGLE,
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let (mut texture, mut view) = (None, None);
        unsafe {
            let device = &self.gpu.device;
            device.CreateTexture2D(&desc, Some(&data), Some(&mut texture))?;
            device.CreateShaderResourceView(texture.as_ref().unwrap(), None, Some(&mut view))?;
        }
        Ok(view.unwrap())
    }

    /// 把 screen 裡視窗後面那一塊當成玻璃要折射的畫面；回傳有沒有拿到
    pub fn take(
        &mut self,
        screen: &ID3D11Texture2D,
        at: (i32, i32),
        view: (u32, u32),
    ) -> Result<bool> {
        let size = (view.0 + MARGIN as u32 * 2, view.1 + MARGIN as u32 * 2);
        if self.ground.as_ref().is_none_or(|g| g.size != size) {
            self.ground = Some(self.new_ground(size)?);
        }
        let ground = self.ground.as_mut().unwrap();
        let mut full = D3D11_TEXTURE2D_DESC::default();
        unsafe { screen.GetDesc(&mut full) };
        // 視窗超出螢幕的部分沒有畫面可以拿
        let (left, top) = (at.0 - MARGIN, at.1 - MARGIN);
        let from = (left.max(0), top.max(0));
        let to = (
            (left + size.0 as i32).min(full.Width as i32),
            (top + size.1 as i32).min(full.Height as i32),
        );
        if to.0 <= from.0 || to.1 <= from.1 {
            return Ok(false);
        }
        ground.valid = [from.0 - left, from.1 - top, to.0 - left, to.1 - top].map(|v| v as f32);
        let area = D3D11_BOX {
            left: from.0 as u32,
            top: from.1 as u32,
            front: 0,
            right: to.0 as u32,
            bottom: to.1 as u32,
            back: 1,
        };
        unsafe {
            let (x, y) = ((from.0 - left) as u32, (from.1 - top) as u32);
            let context = &self.gpu.context;
            context.CopySubresourceRegion(&ground.texture, 0, x, y, 0, screen, 0, Some(&area));
            context.GenerateMips(&ground.view);
        }
        Ok(true)
    }

    /// 取出視窗後面那一塊畫面，回傳有沒有變；at 是視窗左上角在 screen 裡的位置
    pub fn look_behind(
        &mut self,
        screen: &ID3D11Texture2D,
        at: (i32, i32),
        view: (u32, u32),
    ) -> Result<bool> {
        if !self.take(screen, at, view)? {
            return Ok(false);
        }
        let ground = self.ground.as_mut().unwrap();
        let size = ground.size;
        unsafe {
            let context = &self.gpu.context;
            context.CopySubresourceRegion(&ground.copy, 0, 0, 0, 0, &ground.texture, GLANCE, None);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&ground.copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let (width, height) = ((size.0 >> GLANCE) as usize * 4, (size.1 >> GLANCE) as usize);
            let mut same = ground.seen.len() == width * height;
            ground.seen.resize(width * height, 0);
            for (y, old) in ground.seen.chunks_exact_mut(width).enumerate() {
                let row = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                let row = std::slice::from_raw_parts(row, width);
                if row != old {
                    old.copy_from_slice(row);
                    same = false;
                }
            }
            context.Unmap(&ground.copy, 0);
            Ok(!same)
        }
    }

    fn new_ground(&self, size: (u32, u32)) -> Result<Ground> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 0,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: SINGLE,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            ..Default::default()
        };
        let (mut texture, mut view) = (None, None);
        unsafe {
            let device = &self.gpu.device;
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            device.CreateShaderResourceView(texture.as_ref().unwrap(), None, Some(&mut view))?;
        }
        let small = D3D11_TEXTURE2D_DESC {
            Width: size.0 >> GLANCE,
            Height: size.1 >> GLANCE,
            MipLevels: 1,
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            ..desc
        };
        let mut copy = None;
        unsafe {
            self.gpu
                .device
                .CreateTexture2D(&small, None, Some(&mut copy))?
        };
        Ok(Ground {
            copy: copy.unwrap(),
            seen: Vec::new(),
            texture: texture.unwrap(),
            view: view.unwrap(),
            size,
            valid: [0.0; 4],
        })
    }

    /// 其他程式碼也會用同一個顯示卡裝置畫圖，所以每次都重新設定
    pub fn begin(&mut self, target: &ID3D11RenderTargetView, view: (u32, u32)) {
        self.view = view;
        unsafe {
            let context = &self.gpu.context;
            context.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            context.OMSetBlendState(&self.blend, None, u32::MAX);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: view.0 as f32,
                Height: view.1 as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            context.RSSetState(None);
            context.IASetInputLayout(None);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&self.vertex, None);
            let uniforms = Some([Some(self.uniforms.clone())]);
            context.VSSetConstantBuffers(0, uniforms.as_ref().map(|u| &u[..]));
            context.PSSetConstantBuffers(0, uniforms.as_ref().map(|u| &u[..]));
            context.PSSetSamplers(0, Some(&[Some(self.smooth.clone())]));
        }
    }

    /// 手上有後面的畫面，畫得出玻璃
    pub fn ready(&self) -> bool {
        self.ground.is_some()
    }

    /// 一塊玻璃面板，單位是實際像素；還沒擷取到畫面時不畫，回傳 false
    pub fn slab(&self, rect: [f32; 4], round: f32, bevel: f32, paint: &Paint) -> bool {
        let Some(ground) = &self.ground else {
            return false;
        };
        let [r, g, b] = paint.ground;
        let uniforms = Uniforms {
            rect,
            view: [self.view.0 as f32, self.view.1 as f32],
            ground: [ground.size.0 as f32, ground.size.1 as f32],
            valid: ground.valid,
            tint: [1.0, 1.0, 1.0, paint.opacity],
            em: round,
            margin: MARGIN as f32,
            reach: bevel,
            panel: [r, g, b, paint.panel],
            // 0 把後面的畫面轉成灰階，1 保留原本的顏色
            dim: paint.dim,
            ..Default::default()
        };
        unsafe {
            let context = &self.gpu.context;
            context.UpdateSubresource(&self.uniforms, 0, None, (&raw const uniforms).cast(), 0, 0);
            context.PSSetShader(&self.slab, None);
            context.PSSetShaderResources(0, Some(&[None, None, Some(ground.view.clone())]));
            context.Draw(4, 0);
        }
        true
    }

    pub fn draw(&self, line: &Line, x: f32, y: f32, paint: &Paint) {
        let ground = self.ground.as_ref();
        // 還沒擷取到畫面時沒有東西可以折射
        let glass = ground.filter(|_| paint.glass);
        let [r, g, b] = paint.color;
        let [pr, pg, pb] = paint.ground;
        let uniforms = Uniforms {
            // 對齊整數像素，字才不會糊
            rect: [
                x.round(),
                y.round(),
                line.width * paint.scale,
                line.height * paint.scale,
            ],
            view: [self.view.0 as f32, self.view.1 as f32],
            ground: glass.map_or([1.0; 2], |g| [g.size.0 as f32, g.size.1 as f32]),
            valid: glass.map_or([0.0; 4], |g| g.valid),
            tint: [r, g, b, paint.opacity],
            em: line.em * paint.scale,
            progress: paint.progress,
            margin: MARGIN as f32,
            reach: REACH,
            grid: line.grid,
            dim: paint.dim,
            stroke: paint.stroke,
            clip: paint.clip,
            fade: paint.fade,
            panel: [pr, pg, pb, paint.panel],
            shadow: paint.shadow,
            wave: paint.wave,
            upright: line.vertical as u8 as f32,
            blur: paint.blur,
            rest: [0.0; 3],
        };
        unsafe {
            let context = &self.gpu.context;
            context.UpdateSubresource(&self.uniforms, 0, None, (&raw const uniforms).cast(), 0, 0);
            context.PSSetShader(glass.map_or(&self.plain, |_| &self.pixel), None);
            context.PSSetShaderResources(
                0,
                Some(&[
                    Some(line.field.clone()),
                    Some(line.order.clone()),
                    glass.map(|g| g.view.clone()),
                ]),
            );
            context.Draw(4, 0);
        }
    }
}

const SINGLE: DXGI_SAMPLE_DESC = DXGI_SAMPLE_DESC {
    Count: 1,
    Quality: 0,
};

fn compile(entry: windows::core::PCSTR, target: windows::core::PCSTR) -> Result<Vec<u8>> {
    let (mut code, mut errors) = (None, None);
    let bytes = |blob: &ID3DBlob| unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
            .to_vec()
    };
    let result = unsafe {
        D3DCompile(
            SOURCE.as_ptr().cast(),
            SOURCE.len(),
            s!("glass.hlsl"),
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    match (result, code) {
        (Ok(()), Some(code)) => Ok(bytes(&code)),
        (Err(e), _) => Err(errors
            .map(|m: ID3DBlob| Error::new(E_FAIL, String::from_utf8_lossy(&bytes(&m)).as_ref()))
            .unwrap_or(e)),
        _ => Err(E_FAIL.into()),
    }
}

#[cfg(test)]
mod tests;
