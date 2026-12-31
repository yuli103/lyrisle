//! 把一整張畫面畫出來：底色、封面、歌詞、工具列。
//! 畫面的內容全部寫在 Picture 裡，和上一張相同就不用重畫。

use super::{
    fonts::{self, Fonts},
    glass::{Glass, Line, Paint},
    text::{Rasterizer, Style, REACH},
    Gpu,
};
use std::mem::ManuallyDrop;
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::E_OUTOFMEMORY,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D11::{ID3D11RenderTargetView, ID3D11Texture2D},
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT},
                IDXGIDevice, IDXGISurface,
            },
            Imaging::*,
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::Shell::SHCreateMemStream,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
    /// 從 self 到 to，走了 k
    pub fn mix(&self, to: &Self, k: f32) -> Self {
        let at = |a: f32, b: f32| if k >= 1.0 { b } else { a + (b - a) * k };
        Self {
            x: at(self.x, to.x),
            y: at(self.y, to.y),
            w: at(self.w, to.w),
            h: at(self.h, to.h),
        }
    }
    /// 以中心為準縮放
    pub fn zoom(&self, k: f32) -> Self {
        let (w, h) = (self.w * k, self.h * k);
        Self::new(
            self.x + (self.w - w) / 2.0,
            self.y + (self.h - h) / 2.0,
            w,
            h,
        )
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

/// 縮放和平移，單位是縮放前的
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }
    }
}

impl Place {
    pub fn rect(&self, r: &Rect) -> Rect {
        let k = self.zoom;
        Rect::new(r.x * k + self.x, r.y * k + self.y, r.w * k, r.h * k)
    }
}

/// 除了 texts，長度都是縮放前的單位，乘上 scale 才是實際像素
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub size: (u32, u32),
    pub scale: f32,
    pub color: [f32; 3],
    pub ground: [f32; 3],
    /// 底色的深淺
    pub panel: f32,
    /// 用模糊的封面當背景：不透明度
    pub backdrop: f32,
    /// 底色換成玻璃面板，透出後面的桌面
    pub slab: bool,
    /// 戰術玻璃：底色有多少換成後面畫面模糊成的玻璃，以及玻璃上蓋的底色多深
    pub frost: f32,
    pub veil: f32,
    /// 戰術玻璃：玻璃染上多少封面的顏色，桌面的顏色跟著退後
    pub tint: f32,
    /// 戰術玻璃有多少：按鈕變成膠囊，背景亮一點
    pub soft: f32,
    /// 玻璃折射的是自己畫的背景，不是後面的桌面
    pub refract: bool,
    pub radius: f32,
    /// 整個畫面的不透明度，texts 要自己先乘好
    pub opacity: f32,
    /// 底色和背景只占這個範圍，以及圓角多大；None 是整個視窗
    pub frame: Option<(Rect, f32)>,
    /// 底色的左上角和右下角斜切多少，0 是不切
    pub cut: f32,
    /// 畫好的東西整個縮放和平移，出現和離開時用
    pub place: Place,
    /// 封面、按鈕和工具列都是直角
    pub sharp: bool,
    /// 解鎖時的角框：不透明度、離邊緣多遠
    pub corners: (f32, f32),
    pub art: Option<Art>,
    /// 換封面時，前一張還剩多少
    pub past: f32,
    /// 介面的線條和編號，在歌詞的後面；不透明度要自己先乘好
    pub decor: Vec<Sheet>,
    pub texts: Vec<Text>,
    pub bar: Option<Bar>,
    /// 設定視窗的內容
    pub sheets: Vec<Sheet>,
}

impl Picture {
    /// 底色的範圍和圓角
    fn whole(&self) -> (Rect, f32) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let all = Rect::new(0.0, 0.0, w / self.scale, h / self.scale);
        self.frame.unwrap_or((all, self.radius))
    }
}

/// 一疊色塊和字，依序畫，超出範圍的裁掉
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub clip: Rect,
    pub opacity: f32,
    pub marks: Vec<Mark>,
    /// 換樣子時跟著什麼移動
    pub on: Anchor,
    /// 標籤或時間軸占的範圍，換樣子時從這裡走到新的範圍
    pub span: Rect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Anchor {
    #[default]
    Frame,
    /// 上面那排標籤
    Head,
    /// 時間軸
    Time,
    /// 時間軸上面的字
    Foot,
    /// 封面
    Art,
    /// 正在唱的那句
    Line,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Fill {
        rect: Rect,
        radius: f32,
        color: [f32; 3],
        alpha: f32,
        /// 只畫框線時的粗細，0 代表填滿
        line: f32,
    },
    Word {
        text: String,
        style: Style,
        at: (f32, f32),
        color: [f32; 3],
        alpha: f32,
    },
    /// 多邊形
    Shape {
        points: Vec<(f32, f32)>,
        color: [f32; 3],
        alpha: f32,
    },
}

impl Mark {
    /// 字只會移動，不會縮放
    pub fn put(&mut self, place: &Place) {
        let at = |p: &mut (f32, f32)| {
            *p = (p.0 * place.zoom + place.x, p.1 * place.zoom + place.y);
        };
        match self {
            Mark::Fill { rect, radius, .. } => {
                *rect = place.rect(rect);
                *radius *= place.zoom;
            }
            Mark::Word { at: p, .. } => at(p),
            Mark::Shape { points, .. } => points.iter_mut().for_each(at),
        }
    }

    pub fn fade(&mut self, k: f32) {
        match self {
            Mark::Fill { alpha, .. } | Mark::Word { alpha, .. } | Mark::Shape { alpha, .. } => {
                *alpha *= k
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Art {
    pub rect: Rect,
    /// 要自己先乘好整個畫面的
    pub opacity: f32,
    /// 圓角是邊長的幾倍
    pub round: f32,
}

/// 一句歌詞或提示；單位是實際像素
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub text: String,
    pub style: Style,
    /// 文字範圍的左上角，不含陰影
    pub at: (f32, f32),
    pub paint: Paint,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub rect: Rect,
    /// 工具列自己的底色，0 代表直接用視窗的
    pub fill: f32,
    /// 浮在畫面上的小條：圓角多大；0 是貼著視窗下緣
    pub round: f32,
    pub opacity: f32,
    pub progress: f32,
    /// 進度線的不透明度；戰術介面有自己的時間軸，就不用這條
    pub track: f32,
    pub labels: Vec<Label>,
    pub buttons: Vec<Button>,
    /// 滑桿的範圍，和拉到哪裡，0 到 1
    pub slider: Option<(Rect, f32)>,
    /// 按鈕比平常大幾倍，字跟著放大；占滿大螢幕時用
    pub grow: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub rect: Rect,
    pub center: bool,
    pub opacity: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    /// 圖示的 SVG 內容，可以是空的
    pub icon: &'static str,
    pub label: String,
    pub rect: Rect,
    /// 滑鼠移上來、按下去的程度，0 到 1
    pub hover: f32,
    pub down: f32,
    /// 用歌詞顏色填滿的主要按鈕
    pub strong: bool,
}

/// 影響背景的東西；沒變就不用再拿給玻璃看一次
#[derive(PartialEq)]
struct Back {
    size: (u32, u32),
    scale: f32,
    ground: [f32; 3],
    strength: [f32; 4],
    frame: Option<(Rect, f32)>,
    place: Place,
    art: Option<Art>,
    image: usize,
}

struct Drawn {
    text: String,
    style: Style,
    line: Line,
    used: bool,
}

pub struct Painter {
    pub gpu: Gpu,
    pub glass: Glass,
    pub text: Rasterizer,
    canvas: ID2D1DeviceContext5,
    /// 目前這張畫面的縮放和平移，單位是實際像素
    base: Place,
    brush: ID2D1SolidColorBrush,
    wic: IWICImagingFactory,
    lines: Vec<Drawn>,
    icons: Vec<((&'static str, bool, bool), ID2D1SvgDocument)>,
    art: Option<ID2D1Bitmap1>,
    /// 封面縮小後模糊，當全螢幕的背景
    blurred: Option<ID2D1Bitmap1>,
    /// 前一張封面和它的背景，換的時候疊在下面
    old: (Option<ID2D1Bitmap1>, Option<ID2D1Bitmap1>),
    /// 從封面挑出來的歌詞顏色
    pub accent: [f32; 3],
    /// 第幾張封面
    image: usize,
    /// 玻璃手上是哪一張背景
    behind: Option<Back>,
}

impl Painter {
    pub fn new(gpu: Gpu, fonts: Fonts) -> Result<Self> {
        unsafe {
            let device = D2D1CreateDevice(&gpu.device.cast::<IDXGIDevice>()?, None)?;
            let canvas: ID2D1DeviceContext5 = device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?
                .cast()?;
            // 透明視窗上用彩色邊緣的字會有色塊
            canvas.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Self {
                glass: Glass::new(&gpu)?,
                text: Rasterizer::new(fonts)?,
                brush: canvas.CreateSolidColorBrush(&rgba([1.0; 3], 1.0), None)?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                canvas,
                base: Place::default(),
                gpu,
                lines: Vec::new(),
                icons: Vec::new(),
                art: None,
                blurred: None,
                old: (None, None),
                accent: [1.0; 3],
                image: 0,
                behind: None,
            })
        }
    }

    /// 換封面；圖檔壞掉就不顯示
    pub fn set_art(&mut self, image: &[u8]) {
        self.image += 1;
        self.old = (self.art.take(), self.blurred.take());
        self.art = self
            .decode(image)
            .map_err(|e| eprintln!("封面讀不出來：{e}"))
            .ok();
        self.accent = self.pixels(image).map_or([1.0; 3], |p| accent(&p));
        let blurred = self.art.as_ref().map(|art| self.blur(art));
        self.blurred = blurred.and_then(|b| b.map_err(|e| eprintln!("背景做不出來：{e}")).ok());
    }

    pub fn has_art(&self) -> bool {
        self.art.is_some()
    }

    /// 只做一次，之後每張畫面放大貼上就好
    fn blur(&self, art: &ID2D1Bitmap1) -> Result<ID2D1Bitmap1> {
        const SIDE: f32 = 256.0;
        const SPREAD: f32 = 26.0;
        let blank = |format| unsafe {
            self.canvas.CreateBitmap(
                D2D_SIZE_U {
                    width: SIDE as u32,
                    height: SIDE as u32,
                },
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                    ..Default::default()
                },
            )
        };
        // 用浮點存，放大後的漸層才不會有一圈一圈的色階
        let small = blank(DXGI_FORMAT_R16G16B16A16_FLOAT)?;
        let soft = blank(DXGI_FORMAT_R16G16B16A16_FLOAT)?;
        unsafe {
            let whole = Rect::new(0.0, 0.0, SIDE, SIDE).d2d();
            let effect = self.canvas.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            effect.SetInput(0, &small, true);
            effect.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &SPREAD.to_le_bytes(),
            )?;
            effect.SetValue(
                D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32,
                D2D1_PROPERTY_TYPE_ENUM,
                &D2D1_BORDER_MODE_HARD.0.to_le_bytes(),
            )?;
            self.canvas.SetTransform(&Matrix3x2::identity());
            self.canvas.SetTarget(&small);
            self.canvas.BeginDraw();
            self.canvas.DrawBitmap(
                art,
                Some(&whole),
                1.0,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
            let first = self.canvas.EndDraw(None, None);
            self.canvas.SetTarget(&soft);
            self.canvas.BeginDraw();
            self.canvas.DrawImage(
                &effect.GetOutput()?,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_COPY,
            );
            let second = self.canvas.EndDraw(None, None);
            self.canvas.SetTarget(None);
            first.and(second)?;
        }
        Ok(soft)
    }

    fn decode(&self, image: &[u8]) -> Result<ID2D1Bitmap1> {
        let picture = self.shrunk(image, 1000)?;
        unsafe { self.canvas.CreateBitmapFromWicBitmap(&picture, None) }
    }

    /// 縮得很小的封面，每點是藍、綠、紅、透明
    fn pixels(&self, image: &[u8]) -> Result<Vec<u8>> {
        let picture = self.shrunk(image, 48)?;
        let (mut width, mut height) = (0, 0);
        unsafe {
            picture.GetSize(&mut width, &mut height)?;
            let mut out = vec![0; (width * height * 4) as usize];
            picture.CopyPixels(std::ptr::null(), width * 4, &mut out)?;
            Ok(out)
        }
    }

    fn shrunk(&self, image: &[u8], most: u32) -> Result<IWICFormatConverter> {
        unsafe {
            let stream = self.wic.CreateStream()?;
            stream.InitializeFromMemory(image)?;
            let decoder = self.wic.CreateDecoderFromStream(
                &stream,
                std::ptr::null(),
                WICDecodeMetadataCacheOnLoad,
            )?;
            let frame = decoder.GetFrame(0)?;
            let (mut width, mut height) = (0, 0);
            frame.GetSize(&mut width, &mut height)?;
            // 先縮小再畫，邊緣才不會有鋸齒，也省記憶體
            let shrink = (most as f32 / width.max(height).max(1) as f32).min(1.0);
            let size = |v: u32| ((v as f32 * shrink) as u32).max(1);
            let scaler = self.wic.CreateBitmapScaler()?;
            scaler.Initialize(
                &frame,
                size(width),
                size(height),
                WICBitmapInterpolationModeFant,
            )?;
            let converter = self.wic.CreateFormatConverter()?;
            converter.Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            Ok(converter)
        }
    }

    pub fn paint(&mut self, picture: &Picture, target: &ID3D11Texture2D) -> Result<()> {
        let mut view: Option<ID3D11RenderTargetView> = None;
        unsafe {
            self.gpu
                .device
                .CreateRenderTargetView(target, None, Some(&mut view))?;
            let view = view.unwrap();
            self.gpu.context.ClearRenderTargetView(&view, &[0.0; 4]);

            let format = D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            };
            let bitmap = self.canvas.CreateBitmapFromDxgiSurface(
                &target.cast::<IDXGISurface>()?,
                Some(&D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: format,
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                }),
            )?;
            self.canvas.SetTarget(&bitmap);
            let done = self.layers(picture, target, &view);
            self.canvas.SetTarget(None);
            done
        }
    }

    fn layers(
        &mut self,
        p: &Picture,
        target: &ID3D11Texture2D,
        view: &ID3D11RenderTargetView,
    ) -> Result<()> {
        self.base = Place {
            x: p.place.x * p.scale,
            y: p.place.y * p.scale,
            zoom: p.place.zoom * p.scale,
        };
        let slab = p.slab && {
            self.glass.begin(view, p.size);
            let (w, h) = (
                p.size.0 as f32 * p.place.zoom,
                p.size.1 as f32 * p.place.zoom,
            );
            let rect = [self.base.x, self.base.y, w, h];
            let paint = Paint {
                opacity: p.opacity,
                ground: p.ground,
                panel: SLAB,
                ..Default::default()
            };
            let (round, bevel) = (p.radius * self.base.zoom, 13.0 * self.base.zoom);
            self.glass.slab(rect, round, bevel, &paint)
        };
        let frosted = p.frost > 0.0 && self.glass.ready();
        // 讀不到封面時維持原本的玻璃
        let tint = match self.blurred {
            Some(_) => p.tint,
            None => 0.0,
        };
        // 鎖定後的底色可以調淡，玻璃跟著淡
        let seen = p.frost * (p.panel / 0.5).min(1.0);
        if frosted {
            // 玻璃還沒完全出現時，下面是一般的底色
            let (whole, round) = p.whole();
            let plain = p.panel * p.opacity * (1.0 - p.frost);
            self.session(|s| {
                s.fill(&whole, round, p.ground, plain);
                Ok(())
            })?;
            self.glass.begin(view, p.size);
            let r = self.base.rect(&whole);
            let paint = Paint {
                opacity: p.opacity * seen,
                ground: p.ground,
                panel: p.veil + (0.42 - p.veil) * tint,
                dim: 1.0 - 0.6 * tint,
                ..Default::default()
            };
            let zoom = self.base.zoom;
            self.glass
                .slab([r.x, r.y, r.w, r.h], round * zoom, 11.0 * zoom, &paint);
            self.session(|s| s.wash(p, [0.5, 0.42], tint * seen).map(|_| ()))?;
        }
        self.session(|s| s.within(p, |s| s.back(p, !slab && !frosted)))?;
        let behind = p.refract.then(|| Back {
            size: p.size,
            scale: p.scale,
            ground: p.ground,
            strength: [p.panel, p.backdrop, p.opacity, p.past],
            frame: p.frame,
            place: p.place,
            art: p.art,
            image: self.image,
        });
        if behind != self.behind {
            if p.refract {
                self.glass.take(target, (0, 0), p.size)?;
            }
            self.behind = behind;
        }
        // 玻璃看不到這些，背景才不用每次重新拿
        if !p.decor.is_empty() {
            self.session(|s| p.decor.iter().try_for_each(|d| s.sheet(d, d.opacity)))?;
        }

        self.lines.iter_mut().for_each(|l| l.used = false);
        self.prepare(&p.texts)?;
        self.glass.begin(view, p.size);
        for t in &p.texts {
            let Some(i) = self.known(t) else { continue };
            // 看不到的不畫，但形狀留著，馬上就會用到
            self.lines[i].used = true;
            if t.paint.opacity <= 0.0 {
                continue;
            }
            let (x, y) = (p.place.x * p.scale, p.place.y * p.scale);
            let zoom = p.place.zoom;
            let shift = [x, y, x, y];
            let paint = Paint {
                scale: t.paint.scale * zoom,
                clip: std::array::from_fn(|k| t.paint.clip[k] * zoom + shift[k]),
                ..t.paint
            };
            let pad = (t.style.size * REACH).ceil() * paint.scale;
            let line = &self.lines[i].line;
            let at = (t.at.0 * zoom + x - pad, t.at.1 * zoom + y - pad);
            self.glass.draw(line, at.0, at.1, &paint);
        }
        self.lines.retain(|l| l.used);

        self.session(|s| s.front(p))
    }

    /// 先算好還沒有的形狀，幾句一起算。算一次就留著，直到畫面上不再出現
    pub fn prepare(&mut self, texts: &[Text]) -> Result<()> {
        let mut new: Vec<&Text> = Vec::new();
        for t in texts {
            let same = |o: &&Text| o.text == t.text && o.style == t.style;
            if self.known(t).is_none() && !new.iter().any(same) {
                new.push(t);
            }
        }
        let most = std::thread::available_parallelism().map_or(1, |n| n.get());
        for some in new.chunks(most) {
            let drafts = some.iter().map(|t| self.text.draft(&t.text, &t.style));
            let drafts = drafts.collect::<Result<Vec<_>>>()?;
            let shapes: Vec<_> = match some.len() {
                1 => drafts.into_iter().map(|d| d.finish()).collect(),
                _ => std::thread::scope(|scope| {
                    let work = drafts.into_iter().map(|d| scope.spawn(|| d.finish()));
                    let work: Vec<_> = work.collect();
                    let done = work.into_iter().map(|w| w.join().expect("形狀算不出來"));
                    done.collect()
                }),
            };
            for (t, shape) in some.iter().zip(shapes) {
                self.lines.push(Drawn {
                    text: t.text.clone(),
                    style: t.style.clone(),
                    line: self.glass.line(&shape, t.style.vertical)?,
                    used: true,
                });
            }
        }
        Ok(())
    }

    fn known(&self, t: &Text) -> Option<usize> {
        let same = |l: &Drawn| l.text == t.text && l.style == t.style;
        self.lines.iter().position(same)
    }

    /// 放大 zoom 倍，左上角放在 at；都是縮放前的單位
    fn turn(&self, zoom: f32, at: (f32, f32)) {
        let b = self.base;
        unsafe {
            self.canvas.SetTransform(&Matrix3x2 {
                M11: zoom * b.zoom,
                M12: 0.0,
                M21: 0.0,
                M22: zoom * b.zoom,
                M31: at.0 * b.zoom + b.x,
                M32: at.1 * b.zoom + b.y,
            });
        }
    }

    fn session(&mut self, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        unsafe {
            self.canvas.BeginDraw();
            self.turn(1.0, (0.0, 0.0));
            let drawn = draw(self);
            self.canvas.EndDraw(None, None)?;
            drawn
        }
    }

    /// 斜切兩個角的底色：draw 畫的東西只留在切過的範圍裡
    fn within(&mut self, p: &Picture, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let Some((r, _)) = p.frame.filter(|_| p.cut > 0.0) else {
            return draw(self);
        };
        let cut = p.cut.min(r.w / 2.0).min(r.h / 2.0);
        let (right, bottom) = (r.x + r.w, r.y + r.h);
        unsafe {
            let path = self.canvas.GetFactory()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(Vector2::new(r.x + cut, r.y), D2D1_FIGURE_BEGIN_FILLED);
            for (x, y) in [
                (right, r.y),
                (right, bottom - cut),
                (right - cut, bottom),
                (r.x, bottom),
                (r.x, r.y + cut),
            ] {
                sink.AddLine(Vector2::new(x, y));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            let mut layer = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r.d2d(),
                geometricMask: ManuallyDrop::new(Some(path.cast()?)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.canvas.PushLayer(&layer, None);
            ManuallyDrop::drop(&mut layer.geometricMask);
        }
        let done = draw(self);
        unsafe { self.canvas.PopLayer() };
        done
    }

    fn fill(&self, rect: &Rect, radius: f32, color: [f32; 3], alpha: f32) {
        let shape = D2D1_ROUNDED_RECT {
            rect: rect.d2d(),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.brush.SetColor(&rgba(color, alpha));
            self.canvas.FillRoundedRectangle(&shape, &self.brush);
        }
    }

    /// 鋪上模糊的封面，再壓暗，白色的封面上也要看得清楚字
    fn wash(&mut self, p: &Picture, [color, dark]: [f32; 2], amount: f32) -> Result<()> {
        let (whole, radius) = p.whole();
        let layers = [
            (&self.old.1, p.past > 0.0, 1.0),
            (&self.blurred, true, 1.0 - p.past),
        ];
        let layers = layers.into_iter().filter(|l| l.1 && amount > 0.0);
        let mut any = false;
        for (soft, share) in layers.filter_map(|(soft, _, share)| Some((soft.as_ref()?, share))) {
            any = true;
            // 正方形的圖蓋滿整個畫面，多的裁掉；邊緣最平，再放大一點
            let side = whole.w.max(whole.h) * 1.1;
            let place = Rect::new(
                whole.x + (whole.w - side) / 2.0,
                whole.y + (whole.h - side) / 2.0,
                side,
                side,
            );
            let alpha = color * amount * p.opacity * share;
            // 直角也要裁：換樣子時框比畫布小，沒裁的背景會跑到框的外面
            let mode = match radius > 0.0 {
                true => D2D1_INTERPOLATION_MODE_LINEAR,
                false => D2D1_INTERPOLATION_MODE_CUBIC,
            };
            unsafe {
                let zoom = side / soft.GetSize().width;
                self.pave(soft, &whole, radius, (place.x, place.y, zoom), mode, alpha)?;
            }
        }
        if any {
            self.fill(&whole, radius, p.ground, dark * amount * p.opacity);
        }
        Ok(())
    }

    fn back(&mut self, p: &Picture, solid: bool) -> Result<()> {
        let (whole, radius) = p.whole();
        if solid && p.panel > 0.0 {
            self.fill(&whole, radius, p.ground, p.panel * p.opacity);
        }
        self.wash(p, [1.0, 0.72 - 0.12 * p.soft], p.backdrop)?;
        let (Some(art), Some(image)) = (&p.art, &self.art) else {
            return Ok(());
        };
        let alpha = art.opacity;
        if alpha <= 0.0 || art.rect.w <= 0.0 {
            return Ok(());
        }
        let round = match p.sharp {
            true => 0.0,
            false => (art.rect.w * art.round).max(6.0),
        };
        // 很小的封面不用陰影，會跑到靈動島的外面
        let shade = 0.07 * ((art.rect.w - 40.0) / 40.0).clamp(0.0, 1.0);
        for i in (1..=6).rev() {
            let grow = i as f32 * 2.0;
            let r = Rect::new(
                art.rect.x - grow,
                art.rect.y - grow + 4.0,
                art.rect.w + grow * 2.0,
                art.rect.h + grow * 2.0,
            );
            self.fill(&r, round + grow, [0.0; 3], alpha * shade);
        }
        self.halo(p, art, round)?;
        let old = self.old.0.as_ref().filter(|_| p.past > 0.0);
        if let Some(old) = old {
            self.photo(old, &art.rect, round, 1.0, alpha)?;
        }
        // 新的封面從稍微放大的樣子縮回來
        self.photo(
            image,
            &art.rect,
            round,
            1.0 + 0.08 * p.past,
            alpha * (1.0 - p.past),
        )?;
        // 一圈很淡的亮邊，封面像嵌在玻璃裡
        let edge = 0.16 * p.soft * alpha;
        if edge > 0.0 {
            let r = &art.rect;
            let shape = D2D1_ROUNDED_RECT {
                rect: Rect::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0).d2d(),
                radiusX: round,
                radiusY: round,
            };
            unsafe {
                self.brush.SetColor(&rgba([1.0; 3], edge));
                self.canvas
                    .DrawRoundedRectangle(&shape, &self.brush, 1.0, None);
            }
        }
        Ok(())
    }

    /// 戰術玻璃：封面的顏色往外暈開，和背景接在一起
    fn halo(&self, p: &Picture, art: &Art, round: f32) -> Result<()> {
        const STEPS: i32 = 24;
        let strength = p.soft * art.opacity * ((art.rect.w - 80.0) / 80.0).clamp(0.0, 1.0);
        let layers = [(&self.old.1, p.past), (&self.blurred, 1.0 - p.past)];
        for (soft, share) in layers {
            let Some(soft) = soft.as_ref().filter(|_| strength * share > 0.0) else {
                continue;
            };
            for i in 1..=STEPS {
                let k = i as f32 / STEPS as f32;
                let grow = art.rect.w * 0.2 * k;
                let r = Rect::new(
                    art.rect.x - grow,
                    art.rect.y - grow,
                    art.rect.w + grow * 2.0,
                    art.rect.h + grow * 2.0,
                );
                let zoom = r.w / unsafe { soft.GetSize() }.width;
                let mode = D2D1_INTERPOLATION_MODE_LINEAR;
                // 越外面越淡，看不出一層一層的邊
                let alpha = 0.045 * (1.0 - k) * strength * share;
                unsafe { self.pave(soft, &r, round + grow, (r.x, r.y, zoom), mode, alpha)? };
            }
        }
        Ok(())
    }

    fn photo(
        &self,
        image: &ID2D1Bitmap1,
        rect: &Rect,
        round: f32,
        zoom: f32,
        alpha: f32,
    ) -> Result<()> {
        unsafe {
            let size = image.GetSize();
            // 不是正方形的封面裁掉多出來的部分
            let zoom = (rect.w / size.width).max(rect.h / size.height) * zoom;
            let place = (
                rect.x + (rect.w - size.width * zoom) / 2.0,
                rect.y + (rect.h - size.height * zoom) / 2.0,
                zoom,
            );
            let mode = D2D1_INTERPOLATION_MODE_LINEAR;
            self.pave(image, rect, round, place, mode, alpha)
        }
    }

    /// 用圖填滿圓角矩形；圖的左上角放在 x、y，放大 zoom 倍
    unsafe fn pave(
        &self,
        image: &ID2D1Bitmap1,
        rect: &Rect,
        radius: f32,
        (x, y, zoom): (f32, f32, f32),
        mode: D2D1_INTERPOLATION_MODE,
        alpha: f32,
    ) -> Result<()> {
        let brush = self.canvas.CreateBitmapBrush(
            image,
            Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: mode,
            }),
            Some(&D2D1_BRUSH_PROPERTIES {
                opacity: alpha,
                transform: Matrix3x2 {
                    M11: zoom,
                    M12: 0.0,
                    M21: 0.0,
                    M22: zoom,
                    M31: x,
                    M32: y,
                },
            }),
        )?;
        let shape = D2D1_ROUNDED_RECT {
            rect: rect.d2d(),
            radiusX: radius,
            radiusY: radius,
        };
        self.canvas.FillRoundedRectangle(&shape, &brush);
        Ok(())
    }

    fn front(&mut self, p: &Picture) -> Result<()> {
        if let Some(bar) = p.bar.as_ref().filter(|b| b.opacity > 0.0) {
            self.bar(p, bar, bar.opacity * p.opacity)?;
        }
        for sheet in &p.sheets {
            self.sheet(sheet, sheet.opacity * p.opacity)?;
        }
        let (alpha, inset) = p.corners;
        if alpha > 0.0 {
            self.corners(p, alpha * p.opacity, inset)?;
        }
        Ok(())
    }

    fn sheet(&self, sheet: &Sheet, opacity: f32) -> Result<()> {
        unsafe {
            self.canvas
                .PushAxisAlignedClip(&sheet.clip.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let done = sheet.marks.iter().try_for_each(|m| {
            match m {
                Mark::Fill {
                    rect,
                    radius,
                    color,
                    alpha,
                    line,
                } if *line > 0.0 => unsafe {
                    let shape = D2D1_ROUNDED_RECT {
                        rect: rect.d2d(),
                        radiusX: *radius,
                        radiusY: *radius,
                    };
                    self.brush.SetColor(&rgba(*color, alpha * opacity));
                    self.canvas
                        .DrawRoundedRectangle(&shape, &self.brush, *line, None);
                },
                Mark::Fill {
                    rect,
                    radius,
                    color,
                    alpha,
                    ..
                } => self.fill(rect, *radius, *color, alpha * opacity),
                Mark::Word {
                    text,
                    style,
                    at,
                    color,
                    alpha,
                } => unsafe {
                    let layout = self.text.layout(text, style)?;
                    self.brush.SetColor(&rgba(*color, alpha * opacity));
                    self.canvas.DrawTextLayout(
                        Vector2::new(at.0, at.1),
                        &layout.inner,
                        &self.brush,
                        None,
                        0,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                },
                Mark::Shape {
                    points,
                    color,
                    alpha,
                } => unsafe {
                    let Some((first, rest)) = points.split_first() else {
                        return Ok(());
                    };
                    let path = self.canvas.GetFactory()?.CreatePathGeometry()?;
                    let sink = path.Open()?;
                    sink.BeginFigure(Vector2::new(first.0, first.1), D2D1_FIGURE_BEGIN_FILLED);
                    for p in rest {
                        sink.AddLine(Vector2::new(p.0, p.1));
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    sink.Close()?;
                    self.brush.SetColor(&rgba(*color, alpha * opacity));
                    self.canvas.FillGeometry(&path, &self.brush, None);
                },
            }
            Ok(())
        });
        unsafe { self.canvas.PopAxisAlignedClip() };
        done
    }

    fn bar(&mut self, p: &Picture, bar: &Bar, alpha: f32) -> Result<()> {
        let soft = p.soft > 0.5;
        if bar.fill > 0.0 && bar.round > 0.0 {
            let round = match (p.sharp, soft) {
                (true, _) => 0.0,
                (_, true) => bar.rect.h / 2.0,
                _ => bar.round,
            };
            self.fill(&bar.rect, round, p.ground, bar.fill * alpha);
        } else if bar.fill > 0.0 {
            // 只有下方的角是圓的：往上多畫一點再裁掉
            let mut tall = bar.rect;
            tall.y -= p.radius;
            tall.h += p.radius;
            unsafe {
                self.canvas
                    .PushAxisAlignedClip(&bar.rect.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
                self.fill(&tall, p.radius, p.ground, bar.fill * alpha);
                self.canvas.PopAxisAlignedClip();
            }
        }
        let mut track = Rect::new(bar.rect.x + 14.0, bar.rect.y, bar.rect.w - 28.0, 2.0);
        if bar.round > 0.0 {
            // 進度在小條裡面的下緣
            track.x = bar.rect.x + bar.round;
            track.w = bar.rect.w - bar.round * 2.0;
            track.y = bar.rect.y + bar.rect.h - 5.0;
        }
        let shown = alpha * bar.track;
        self.fill(&track, 1.0, [1.0; 3], 0.14 * shown);
        track.w *= bar.progress;
        self.fill(&track, 1.0, p.color, shown);

        let grow = bar.grow.max(1.0);
        let style = |width: f32| {
            let mut style = label_style(width);
            style.size *= grow;
            style
        };
        for l in &bar.labels {
            let clear = l.opacity * alpha;
            self.label(&l.text, &l.rect, l.center, [1.0; 3], clear, style(l.rect.w))?;
        }
        if let Some((rect, at)) = bar.slider {
            // 戰術介面是方的，其他是圓的
            let knob = 14.0 * grow;
            let thick = 3.0 * grow;
            let (start, length) = (rect.x + knob / 2.0, (rect.w - knob).max(0.0));
            let y = rect.y + (rect.h - thick) / 2.0;
            let line = Rect::new(start, y, length, thick);
            let round = if p.sharp { 0.0 } else { thick / 2.0 };
            self.fill(&line, round, [1.0; 3], 0.24 * alpha);
            let past = Rect {
                w: length * at,
                ..line
            };
            self.fill(&past, round, p.color, alpha);
            let wide = if p.sharp { knob * 0.6 } else { knob };
            let x = start + length * at - wide / 2.0;
            let dot = Rect::new(x, rect.y + (rect.h - knob) / 2.0, wide, knob);
            self.fill(&dot, if p.sharp { 0.0 } else { knob / 2.0 }, p.color, alpha);
        }
        let round = match p.sharp {
            true => 0.0,
            false if p.radius > 6.0 => 10.0,
            false => 4.0,
        };
        for b in &bar.buttons {
            let round = if soft { b.rect.h / 2.0 } else { round };
            // 移上去稍微放大，按下去往內縮
            let zoom = 1.0 + 0.06 * b.hover - 0.12 * b.down;
            let b = &Button {
                rect: b.rect.zoom(zoom),
                ..b.clone()
            };
            if b.strong {
                let keep = 1.0 - 0.18 * b.hover - 0.16 * b.down;
                self.fill(&b.rect, round, p.color.map(|c| c * keep), alpha);
            } else if b.hover > 0.0 || b.down > 0.0 {
                let light = 0.14 * (b.hover + b.down);
                self.fill(&b.rect, round, [1.0; 3], light * alpha);
            }
            let ink = if b.strong { INK } else { [1.0; 3] };
            let bright = if b.strong { 1.0 } else { b.hover.max(b.down) };
            let clear = alpha * (0.82 + 0.18 * bright);
            // 有字也有圖示時，中間留空隙
            let icon = if b.icon.is_empty() {
                0.0
            } else {
                (b.rect.h * 0.52).max(14.0)
            };
            let gap = if b.icon.is_empty() { 0.0 } else { 6.0 * grow };
            let mut text = Rect::default();
            if !b.label.is_empty() {
                text.w = self.text.measure(&b.label, &style(f32::MAX))?.0.ceil() + 1.0;
            }
            let used = icon + if text.w > 0.0 { gap + text.w } else { 0.0 };
            let x = b.rect.x + (b.rect.w - used) / 2.0;
            if !b.icon.is_empty() {
                self.icon(
                    b.icon,
                    (b.strong, p.sharp),
                    (x, b.rect.y + (b.rect.h - icon) / 2.0),
                    icon,
                    clear,
                )?;
            }
            if text.w > 0.0 {
                let place = Rect::new(x + icon + gap, b.rect.y, text.w, b.rect.h);
                self.label(&b.label, &place, false, ink, clear, style(text.w))?;
            }
        }
        Ok(())
    }

    fn label(
        &self,
        text: &str,
        rect: &Rect,
        center: bool,
        color: [f32; 3],
        alpha: f32,
        style: Style,
    ) -> Result<()> {
        if text.is_empty() || rect.w <= 0.0 {
            return Ok(());
        }
        let (width, height) = self.text.measure(text, &style)?;
        let layout = self.text.layout(text, &style)?;
        let x = if center {
            rect.x + ((rect.w - width) / 2.0).max(0.0)
        } else {
            rect.x
        };
        let at = Vector2::new(x, rect.y + (rect.h - height) / 2.0);
        unsafe {
            self.brush.SetColor(&rgba(color, alpha));
            self.canvas.DrawTextLayout(
                at,
                &layout.inner,
                &self.brush,
                None,
                0,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }

    fn icon(
        &mut self,
        shape: &'static str,
        (strong, sharp): (bool, bool),
        at: (f32, f32),
        size: f32,
        alpha: f32,
    ) -> Result<()> {
        let key = (shape, strong, sharp);
        let i = match self.icons.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                let ink = if strong { "#171717" } else { "#fff" };
                // 戰術介面的圖示沒有圓頭和圓角
                let (cap, join) = match sharp {
                    true => ("square", "miter"),
                    false => ("round", "round"),
                };
                let shape = if sharp { squared(shape) } else { shape.into() };
                let svg = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" fill="none" stroke="{ink}" stroke-width="2" stroke-linecap="{cap}" stroke-linejoin="{join}">{shape}</svg>"#
                );
                let size = D2D_SIZE_F {
                    width: 24.0,
                    height: 24.0,
                };
                let document = unsafe {
                    let stream = SHCreateMemStream(Some(svg.as_bytes()))
                        .ok_or(windows::core::Error::from(E_OUTOFMEMORY))?;
                    self.canvas.CreateSvgDocument(&stream, size)?
                };
                self.icons.push((key, document));
                self.icons.len() - 1
            }
        };
        self.turn(size / 24.0, at);
        unsafe {
            let layer = D2D1_LAYER_PARAMETERS1 {
                contentBounds: Rect::new(0.0, 0.0, 24.0, 24.0).d2d(),
                maskTransform: Matrix3x2::identity(),
                opacity: alpha,
                ..Default::default()
            };
            self.canvas.PushLayer(&layer, None);
            self.canvas.DrawSvgDocument(&self.icons[i].1);
            self.canvas.PopLayer();
            self.turn(1.0, (0.0, 0.0));
        }
        Ok(())
    }

    /// 解鎖時像取景框一樣標出範圍，右下角是縮放把手
    fn corners(&self, p: &Picture, alpha: f32, inset: f32) -> Result<()> {
        let whole = Rect::new(
            0.0,
            0.0,
            p.size.0 as f32 / p.scale,
            p.size.1 as f32 / p.scale,
        );
        let Rect { x, y, w, h } = p.frame.map_or(whole, |f| f.0);
        let (left, top, right, bottom) = (x, y, x + w, y + h);
        // 圓角大的時候角框要順著它，才不會跑到外面
        let radius = match p.radius {
            r if r > 16.0 => r - 3.0,
            r if r > 6.0 => 9.0,
            _ => 0.0,
        };
        let long = (radius + 1.0).max(14.0);
        // 每一角都是「直線、圓角、直線」
        let corner = |x: f32, y: f32, dx: f32, dy: f32, width: f32, alpha: f32| -> Result<()> {
            unsafe {
                let factory = self.canvas.GetFactory()?;
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(Vector2::new(x, y + long * dy), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLine(Vector2::new(x, y + radius * dy));
                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                    point1: Vector2::new(x, y),
                    point2: Vector2::new(x + radius * dx, y),
                });
                sink.AddLine(Vector2::new(x + long * dx, y));
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                self.brush.SetColor(&rgba(p.color, alpha));
                self.canvas.DrawGeometry(&path, &self.brush, width, None);
            }
            Ok(())
        };
        if p.soft > 0.5 {
            // 圓角和亮邊已經標出範圍，只留縮放把手：和圓角同心的一小段弧
            let round = p.radius.max(14.0);
            let (cx, cy, r) = (right - round, bottom - round, round - 6.0);
            let at = |turn: f32, r: f32| {
                let turn = turn.to_radians();
                Vector2::new(cx + r * turn.cos(), cy + r * turn.sin())
            };
            unsafe {
                let path = self.canvas.GetFactory()?.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(at(15.0, r), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                    point1: at(45.0, r / 30f32.to_radians().cos()),
                    point2: at(75.0, r),
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                self.brush.SetColor(&rgba(p.color, alpha * p.soft));
                self.canvas.DrawGeometry(&path, &self.brush, 2.0, None);
            }
            return Ok(());
        }
        corner(left + inset, top + inset, 1.0, 1.0, 1.5, alpha)?;
        corner(right - inset, top + inset, -1.0, 1.0, 1.5, alpha)?;
        corner(left + inset, bottom - inset, 1.0, -1.0, 1.5, alpha)?;
        corner(
            right - 5.0,
            bottom - 5.0,
            -1.0,
            -1.0,
            2.0,
            (alpha / 0.7).min(1.0),
        )
    }
}

/// 圖示的圓角換成直角
fn squared(shape: &str) -> String {
    let corners = [
        (r#" rx="2""#, ""),
        (r#" ry="2""#, ""),
        ("a2 2 0 0 0-2 2", "h-2v2"),
        ("a2 2 0 0 0-2-2", "v-2h-2"),
        ("a2 2 0 0 0 2 2", "v2h2"),
        ("a2 2 0 0 0 2-2", "h2v-2"),
        ("a2 2 0 0 1-2 2", "v2h-2"),
        ("a2 2 0 0 1-2-2", "h-2v-2"),
        ("a2 2 0 0 1 2 2", "h2v2"),
        ("a2 2 0 0 1 2-2", "v-2h2"),
    ];
    let mut out = shape.to_string();
    for (round, square) in corners {
        out = out.replace(round, square);
    }
    out
}

/// 人眼覺得多亮，0 到 1
pub fn luminance(color: [f32; 3]) -> f32 {
    let [r, g, b] = color.map(|c| match c {
        c if c <= 0.04045 => c / 12.92,
        c => ((c + 0.055) / 1.055).powf(2.4),
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// 從封面挑一個當歌詞的顏色：占得多又鮮豔的色相，再調亮到深色底上也看得清楚。
/// 幾乎沒有顏色的封面用白色
fn accent(pixels: &[u8]) -> [f32; 3] {
    const BINS: usize = 24;
    let mut bins = [(0.0f32, [0.0f32; 3]); BINS];
    let mut total = 0.0;
    for p in pixels.chunks_exact(4) {
        let c = [p[2], p[1], p[0]].map(|v| v as f32 / 255.0);
        let (most, least) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let vivid = most - least;
        total += 1.0;
        if vivid < 0.08 {
            continue;
        }
        let hue = if most == c[0] {
            (c[1] - c[2]) / vivid
        } else if most == c[1] {
            (c[2] - c[0]) / vivid + 2.0
        } else {
            (c[0] - c[1]) / vivid + 4.0
        };
        let bin = &mut bins[(hue.rem_euclid(6.0) / 6.0 * BINS as f32) as usize % BINS];
        bin.0 += vivid;
        (0..3).for_each(|i| bin.1[i] += c[i] * vivid);
    }
    // 相近的色相分在兩格時，合起來算才公平
    let around = |i: usize| [(i + BINS - 1) % BINS, i, (i + 1) % BINS];
    let score = |i: usize| -> f32 { around(i).iter().map(|&j| bins[j].0).sum() };
    let best = (0..BINS).max_by(|&a, &b| score(a).total_cmp(&score(b)));
    let Some(best) = best.filter(|&i| score(i) > total * 0.02) else {
        return [1.0; 3];
    };
    let weight = score(best);
    let mut color = [0, 1, 2].map(|k| {
        let sum: f32 = around(best).iter().map(|&j| bins[j].1[k]).sum();
        sum / weight
    });
    let most = color.iter().fold(0.0f32, |a, &b| a.max(b)).max(0.001);
    color = color.map(|c| c / most);
    // 混入白色直到夠亮
    let mut white = 0.0;
    let mixed = |white: f32| color.map(|c| c + (1.0 - c) * white);
    while luminance(mixed(white)) < 0.6 && white < 1.0 {
        white += 0.02;
    }
    mixed(white)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cover_color_is_always_bright_enough_to_read() {
        let cover = |parts: &[([u8; 3], usize)]| -> Vec<u8> {
            let dots = parts
                .iter()
                .flat_map(|(c, n)| vec![[c[2], c[1], c[0], 255]; *n]);
            dots.flatten().collect()
        };
        // 沒有顏色的封面不硬挑一個
        for gray in [[0, 0, 0], [255, 255, 255], [90, 92, 91]] {
            assert_eq!(accent(&cover(&[(gray, 100)])), [1.0; 3]);
        }
        let blue = accent(&cover(&[([10, 20, 90], 60), ([240, 240, 240], 40)]));
        assert!(blue[2] > blue[0] + 0.1 && blue[2] >= blue[1], "{blue:?}");
        // 黑底上的一小塊紅色仍然是這張封面的顏色
        let red = accent(&cover(&[([200, 20, 30], 8), ([5, 5, 5], 92)]));
        assert!(red[0] > red[1] + 0.1 && red[0] > red[2] + 0.1, "{red:?}");
        for hue in 0..36 {
            let wave = |p: f32| (((hue as f32 / 5.73 + p).cos() * 0.5 + 0.5) * 255.0) as u8;
            let color = accent(&cover(&[([wave(0.0), wave(2.1), wave(4.2)], 10)]));
            // 和深色底的對比，一般建議至少 7
            let dark = luminance([10.0 / 255.0, 12.0 / 255.0, 16.0 / 255.0]);
            assert!((luminance(color) + 0.05) / (dark + 0.05) > 7.0, "{color:?}");
        }
    }
}

/// 自己的介面只用黑、灰、白；顏色留給歌詞
pub(crate) const INK: [f32; 3] = [23.0 / 255.0; 3];
pub(crate) const GROUND: [f32; 3] = [22.0 / 255.0; 3];
pub(crate) const WHITE: [f32; 3] = [1.0; 3];
/// 玻璃面板的底色有多深。後面是全白的畫面時，白字也要看得清楚
const SLAB: f32 = 0.8;

/// 工具列的字
pub fn label_style(width: f32) -> Style {
    Style {
        face: fonts::plain(),
        size: 13.0,
        vertical: false,
        wrap: width.min(10_000.0),
        spacing: 0.0,
        leading: 0.0,
        center: false,
        trim: true,
    }
}

fn rgba([r, g, b]: [f32; 3], a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}
