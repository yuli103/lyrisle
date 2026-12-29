//! 測試用：不開視窗，畫在記憶體裡，再疊回背景，得到眼睛看到的樣子。

use super::{
    fonts::Fonts,
    painter::{Painter, Picture},
    Gpu,
};
use std::{fs, path::Path};
use windows::Win32::{
    Graphics::{
        Direct3D11::*,
        Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
    },
    System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

pub struct Bench {
    pub painter: Painter,
}

impl Bench {
    pub fn new() -> Self {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fonts");
        let gpu = Gpu::software().unwrap();
        Self {
            painter: Painter::new(gpu, Fonts::new(&fonts).unwrap()).unwrap(),
        }
    }

    fn texture(
        &self,
        (width, height): (u32, u32),
        usage: D3D11_USAGE,
        bind: u32,
        data: Option<&[u8]>,
    ) -> ID3D11Texture2D {
        let read = usage == D3D11_USAGE_STAGING;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: usage,
            BindFlags: bind,
            CPUAccessFlags: if read {
                D3D11_CPU_ACCESS_READ.0 as u32
            } else {
                0
            },
            ..Default::default()
        };
        let data = data.map(|d| D3D11_SUBRESOURCE_DATA {
            pSysMem: d.as_ptr().cast(),
            SysMemPitch: width * 4,
            SysMemSlicePitch: 0,
        });
        let mut texture = None;
        let device = &self.painter.gpu.device;
        let data = data.as_ref().map(|d| d as _);
        unsafe {
            device
                .CreateTexture2D(&desc, data, Some(&mut texture))
                .unwrap()
        };
        texture.unwrap()
    }

    /// 讓玻璃看到背景
    pub fn look(&mut self, back: &[u8], size: (u32, u32)) -> bool {
        let screen = self.texture(size, D3D11_USAGE_DEFAULT, 0, Some(back));
        self.painter
            .glass
            .look_behind(&screen, (0, 0), size)
            .unwrap()
    }

    /// 背景與結果都是 BGRA
    pub fn render(&mut self, back: &[u8], picture: &Picture) -> Vec<u8> {
        let size = picture.size;
        let bind = (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32;
        let target = self.texture(size, D3D11_USAGE_DEFAULT, bind, None);
        self.painter.paint(picture, &target).unwrap();
        let copy = self.texture(size, D3D11_USAGE_STAGING, 0, None);
        let mut out = back.to_vec();
        let width = size.0 as usize * 4;
        unsafe {
            let context = &self.painter.gpu.context;
            context.CopyResource(&copy, &target);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            context
                .Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))
                .unwrap();
            for (y, line) in out.chunks_exact_mut(width).enumerate() {
                let row = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                let row = std::slice::from_raw_parts(row, width);
                for (o, p) in line.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                    for c in 0..3 {
                        let under = o[c] as u32 * (255 - p[3] as u32) / 255;
                        o[c] = (p[c] as u32 + under).min(255) as u8;
                    }
                }
            }
            context.Unmap(&copy, 0);
        }
        out
    }
}

pub fn back(size: (u32, u32), paint: impl Fn(f32, f32) -> [u8; 3]) -> Vec<u8> {
    (0..size.0 * size.1)
        .flat_map(|i| {
            let [r, g, b] = paint((i % size.0) as f32, (i / size.0) as f32);
            [b, g, r, 255]
        })
        .collect()
}

/// 存到 target/preview 供人看
pub fn save(name: &str, size: (u32, u32), pixels: &[u8]) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/preview");
    fs::create_dir_all(&dir).unwrap();
    let rgb: Vec<u8> = pixels
        .chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    let file = fs::File::create(dir.join(format!("{name}.png"))).unwrap();
    let mut png = png::Encoder::new(file, size.0, size.1);
    png.set_color(png::ColorType::Rgb);
    png.write_header().unwrap().write_image_data(&rgb).unwrap();
}
