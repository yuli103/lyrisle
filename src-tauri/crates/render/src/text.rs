//! 把一句歌詞變成玻璃需要的形狀：覆蓋率、表面斜度、到筆畫邊緣的距離，以及唱到的順序。

use super::fonts::{Face, Fonts};
use std::ops::Range;
use windows::{
    core::{implement, IUnknown, Interface, Ref, Result, BOOL},
    Win32::{
        Foundation::E_NOTIMPL,
        Graphics::{
            Direct2D::{
                Common::{D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
                D2D1CreateFactory, ID2D1Factory, D2D1_DRAW_TEXT_OPTIONS_NONE,
                D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
            },
            DirectWrite::*,
            Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
                WICBitmapCacheOnLoad,
            },
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    },
};
use windows_numerics::{Matrix3x2, Vector2};

/// 形狀以兩倍大小計算，細筆畫的斜度才準；繪製時剛好四點平均成一點
const SCALE: usize = 2;
/// 距離記錄到字級的幾倍，超過就當作最遠；陰影也只畫到這裡
pub const REACH: f32 = 0.25;
/// 玻璃邊緣彎曲的寬度，以字級為單位
const BEVEL: f32 = 0.075;

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub face: Face,
    /// 字級，單位是實際像素
    pub size: f32,
    pub vertical: bool,
    /// 超過這個長度就換行
    pub wrap: f32,
    /// 字距與行高，以字級為單位；行高 0 代表照字型的設計
    pub spacing: f32,
    pub leading: f32,
    /// 每行置中，而且各行長度盡量接近
    pub center: bool,
    /// 只留一行，放不下就用刪節號
    pub trim: bool,
}

pub struct Shape {
    /// 繪製時的大小，含四周留給陰影的空間
    pub width: u32,
    pub height: u32,
    pub em: f32,
    pub columns: u32,
    pub rows: u32,
    /// 每點四個值：覆蓋率、橫向斜度、縱向斜度、到邊緣的距離
    pub field: Vec<u8>,
    /// 每點是第幾個字的什麼位置，唱到 3.5 就是第四個字唱了一半
    pub order: Vec<f32>,
}

/// 已經排好、畫好，還沒算距離和斜度。後面只剩計算，可以交給別的執行緒
pub struct Draft {
    width: u32,
    height: u32,
    em: f32,
    columns: usize,
    rows: usize,
    coverage: Vec<f32>,
    order: Vec<f32>,
}

impl Draft {
    /// 最花時間的一步，字越大越久
    pub fn finish(self) -> Shape {
        let em = self.em * SCALE as f32;
        Shape {
            width: self.width,
            height: self.height,
            em: self.em,
            columns: self.columns as u32,
            rows: self.rows as u32,
            field: field(&self.coverage, self.columns, self.rows, em),
            order: self.order,
        }
    }
}

pub struct Rasterizer {
    fonts: Fonts,
    d2d: ID2D1Factory,
    wic: IWICImagingFactory,
}

/// 直式裡橫排的數字：在原本的位置留一格，數字另外畫上去
struct Upright {
    range: DWRITE_TEXT_RANGE,
    digits: IDWriteTextLayout,
    em: f32,
}

pub struct Layout {
    pub inner: IDWriteTextLayout,
    uprights: Vec<Upright>,
}

impl Rasterizer {
    /// 呼叫的執行緒要先初始化 COM
    pub fn new(fonts: Fonts) -> Result<Self> {
        unsafe {
            Ok(Self {
                fonts,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
            })
        }
    }

    /// 排好後占的寬和高
    pub fn measure(&self, text: &str, style: &Style) -> Result<(f32, f32)> {
        let mut box_ = DWRITE_TEXT_METRICS::default();
        unsafe { self.layout(text, style)?.inner.GetMetrics(&mut box_)? };
        Ok((box_.width, box_.height))
    }

    pub fn shape(&self, text: &str, style: &Style) -> Result<Shape> {
        self.draft(text, style).map(Draft::finish)
    }

    pub fn draft(&self, text: &str, style: &Style) -> Result<Draft> {
        let layout = self.layout(text, style)?;
        let mut box_ = DWRITE_TEXT_METRICS::default();
        unsafe { layout.inner.GetMetrics(&mut box_)? };
        let pad = (style.size * REACH).ceil();
        let width = (box_.width + pad * 2.0).ceil() as u32;
        let height = (box_.height + pad * 2.0).ceil() as u32;
        let origin = (pad - box_.left, pad - box_.top);
        let (columns, rows) = (width as usize * SCALE, height as usize * SCALE);

        let coverage = self.draw(&layout, origin, columns, rows)?;
        let order = order(&layout.inner, text, origin, columns, rows)?;
        Ok(Draft {
            width,
            height,
            em: style.size,
            columns,
            rows,
            coverage,
            order,
        })
    }

    pub fn layout(&self, text: &str, style: &Style) -> Result<Layout> {
        const FREE: f32 = 10_000.0;
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut uprights = Vec::new();
        unsafe {
            let format = self.fonts.format(&style.face, style.size)?;
            if style.leading > 0.0 {
                let line = style.size * style.leading;
                // 讓字落在行高的中間；直式的基準線本來就在中間
                let baseline = line / 2.0
                    + if style.vertical {
                        0.0
                    } else {
                        style.size * 0.36
                    };
                format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, baseline)?;
            }
            let (width, height) = if style.vertical {
                format.SetReadingDirection(DWRITE_READING_DIRECTION_TOP_TO_BOTTOM)?;
                format.SetFlowDirection(DWRITE_FLOW_DIRECTION_RIGHT_TO_LEFT)?;
                (FREE, style.wrap)
            } else {
                (style.wrap, FREE)
            };
            if style.trim {
                let sign = self.fonts.dwrite.CreateEllipsisTrimmingSign(&format)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                format.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &sign,
                )?;
            }
            let inner = self
                .fonts
                .dwrite
                .CreateTextLayout(&units, &format, width, height)?;
            let whole = DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: units.len() as u32,
            };
            let more: IDWriteTextLayout2 = inner.cast()?;
            more.SetFontFallback(&self.fonts.fallback(&style.face)?)?;
            if style.spacing != 0.0 {
                more.SetCharacterSpacing(0.0, style.spacing * style.size, 0.0, whole)?;
            }
            if style.vertical {
                for at in upright_digits(&units) {
                    let range = DWRITE_TEXT_RANGE {
                        startPosition: at.start as u32,
                        length: at.len() as u32,
                    };
                    let cell: IDWriteInlineObject = Cell(style.size).into();
                    inner.SetInlineObject(&cell, range)?;
                    let format = self.fonts.format(&style.face, style.size)?;
                    let digits = self
                        .fonts
                        .dwrite
                        .CreateTextLayout(&units[at], &format, FREE, FREE)?;
                    uprights.push(Upright {
                        range,
                        digits,
                        em: style.size,
                    });
                }
            }
            if style.center {
                balance(&inner, style.wrap)?;
                inner.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            Ok(Layout { inner, uprights })
        }
    }

    fn draw(
        &self,
        layout: &Layout,
        origin: (f32, f32),
        columns: usize,
        rows: usize,
    ) -> Result<Vec<f32>> {
        let mut pixels = vec![0u8; columns * rows * 4];
        unsafe {
            let bitmap = self.wic.CreateBitmap(
                columns as u32,
                rows as u32,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let target = self.d2d.CreateWicBitmapRenderTarget(
                &bitmap,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT::default(),
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )?;
            let white = D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            };
            let brush = target.CreateSolidColorBrush(&white, None)?;
            target.BeginDraw();
            target.Clear(None);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let double = Matrix3x2::scale(SCALE as f32, SCALE as f32);
            target.SetTransform(&double);
            let at = Vector2::new(origin.0, origin.1);
            target.DrawTextLayout(at, &layout.inner, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            for u in &layout.uprights {
                let cell = spot(&layout.inner, u.range, origin)?;
                let mut size = DWRITE_TEXT_METRICS::default();
                u.digits.GetMetrics(&mut size)?;
                // 兩位數比一格寬時壓扁一點
                let squeeze = (u.em / size.width).min(1.0);
                let x = cell.left + (cell.width - size.width * squeeze) / 2.0;
                let y = cell.top + (u.em - size.height) / 2.0;
                target.SetTransform(
                    &(Matrix3x2 {
                        M11: squeeze,
                        M12: 0.0,
                        M21: 0.0,
                        M22: 1.0,
                        M31: x,
                        M32: y,
                    } * double),
                );
                target.DrawTextLayout(
                    Vector2::zero(),
                    &u.digits,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            target.EndDraw(None, None)?;
            bitmap.CopyPixels(std::ptr::null(), columns as u32 * 4, &mut pixels)?;
        }
        Ok(pixels
            .chunks_exact(4)
            .map(|p| p[3] as f32 / 255.0)
            .collect())
    }
}

/// 找出行數不變的最窄寬度，各行才不會長短差很多
unsafe fn balance(layout: &IDWriteTextLayout, wrap: f32) -> Result<()> {
    let measure = || {
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m).map(|_| m)
    };
    let first = measure()?;
    if first.lineCount <= 1 {
        return layout.SetMaxWidth(first.widthIncludingTrailingWhitespace.min(wrap).ceil());
    }
    // 再窄就要把單字拆開了
    let mut narrow = layout.DetermineMinWidth()?.min(wrap);
    let mut wide = wrap;
    while wide - narrow > 1.0 {
        let middle = (narrow + wide) / 2.0;
        layout.SetMaxWidth(middle)?;
        if measure()?.lineCount > first.lineCount {
            narrow = middle;
        } else {
            wide = middle;
        }
    }
    layout.SetMaxWidth(wide.ceil().min(wrap))
}

fn spot(
    layout: &IDWriteTextLayout,
    range: DWRITE_TEXT_RANGE,
    origin: (f32, f32),
) -> Result<DWRITE_HIT_TEST_METRICS> {
    let (mut spot, mut count) = ([DWRITE_HIT_TEST_METRICS::default(); 4], 0);
    unsafe {
        layout.HitTestTextRange(
            range.startPosition,
            range.length,
            origin.0,
            origin.1,
            Some(&mut spot),
            &mut count,
        )?
    };
    Ok(spot[0])
}

/// 占一格的空位
#[implement(IDWriteInlineObject)]
struct Cell(f32);

impl IDWriteInlineObject_Impl for Cell_Impl {
    fn Draw(
        &self,
        _: *const core::ffi::c_void,
        _: Ref<IDWriteTextRenderer>,
        _: f32,
        _: f32,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
    fn GetMetrics(&self) -> Result<DWRITE_INLINE_OBJECT_METRICS> {
        Ok(DWRITE_INLINE_OBJECT_METRICS {
            width: self.0,
            height: self.0,
            baseline: self.0 / 2.0,
            supportsSideways: true.into(),
        })
    }
    fn GetOverhangMetrics(&self) -> Result<DWRITE_OVERHANG_METRICS> {
        Ok(Default::default())
    }
    fn GetBreakConditions(
        &self,
        _: *mut DWRITE_BREAK_CONDITION,
        _: *mut DWRITE_BREAK_CONDITION,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

/// 直式裡一到兩位的數字橫排在同一格；更長的、和英文連在一起的照樣橫躺
fn upright_digits(text: &[u16]) -> Vec<Range<usize>> {
    let part =
        |c: &u16| char::from_u32(*c as u32).is_some_and(|c| c.is_ascii_alphanumeric() || c == '.');
    let mut found = Vec::new();
    let mut at = 0;
    for run in text.chunk_by(|a, b| part(a) == part(b)) {
        if run.len() <= 2 && run.iter().all(|c| (48..58).contains(c)) {
            found.push(at..at + run.len());
        }
        at += run.len();
    }
    found
}

/// 直式時，貼著中日韓文的半形標點換成全形，才會跟著轉正。字數不變
pub fn widen(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let cjk = |i: Option<usize>| {
        i.and_then(|i| chars.get(i))
            .is_some_and(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}'))
    };
    let wide = |(i, c): (usize, &char)| match c {
        '~' if cjk(i.checked_sub(1)) || cjk(Some(i + 1)) => '〜',
        '!' | '?' | ',' | ':' | ';' | '(' | ')' if cjk(i.checked_sub(1)) || cjk(Some(i + 1)) => {
            char::from_u32(*c as u32 + 0xfee0).unwrap()
        }
        c => *c,
    };
    chars.iter().enumerate().map(wide).collect()
}

/// 沿著閱讀方向，每個字占一個單位
fn order(
    layout: &IDWriteTextLayout,
    text: &str,
    origin: (f32, f32),
    columns: usize,
    rows: usize,
) -> Result<Vec<f32>> {
    let vertical =
        unsafe { layout.GetReadingDirection() } == DWRITE_READING_DIRECTION_TOP_TO_BOTTOM;
    let scale = SCALE as f32;
    // 陰影會超出字的範圍，所以每個字往外多填一圈，但不蓋掉隔壁的字
    let pad = (origin.0.max(origin.1) * scale) as usize;
    let mut order = vec![f32::NAN; columns * rows];
    let mut spots = Vec::new();
    let mut at = 0;
    for (index, c) in text.chars().enumerate() {
        let range = DWRITE_TEXT_RANGE {
            startPosition: at,
            length: c.len_utf16() as u32,
        };
        let s = spot(layout, range, origin)?;
        at += range.length;
        let (left, top) = (s.left * scale, s.top * scale);
        let (width, height) = (s.width * scale, s.height * scale);
        spots.push((index, left, top, width, height));
    }
    let around = |from: f32, size: f32, pad: usize, limit: usize| {
        (from.max(0.0) as usize).saturating_sub(pad)
            ..((from + size).ceil() as usize + pad).min(limit)
    };
    for (pad, &(index, left, top, width, height)) in [0, pad]
        .into_iter()
        .flat_map(|pad| spots.iter().map(move |s| (pad, s)))
    {
        for y in around(top, height, pad, rows) {
            for x in around(left, width, pad, columns) {
                if pad > 0 && !order[y * columns + x].is_nan() {
                    continue;
                }
                let part = if vertical {
                    (y as f32 - top) / height
                } else {
                    (x as f32 - left) / width
                };
                order[y * columns + x] = index as f32 + part.clamp(0.0, 1.0);
            }
        }
    }
    order
        .iter_mut()
        .filter(|o| o.is_nan())
        .for_each(|o| *o = 0.0);
    Ok(order)
}

fn field(coverage: &[f32], columns: usize, rows: usize, em: f32) -> Vec<u8> {
    let distance = distance(coverage, columns, rows);
    // 邊緣圓、中間平的隆起；細筆畫還沒到平的地方就碰到對面，自然變成圓柱
    let bevel = em * BEVEL;
    let mut surface: Vec<f32> = distance
        .iter()
        .map(|d| {
            let t = 1.0 - (-d / bevel).clamp(0.0, 1.0);
            (1.0 - t * t).sqrt() * bevel
        })
        .collect();
    let radius = ((em * 0.012).round() as usize).max(1);
    for _ in 0..2 {
        surface = blur(&surface, columns, rows, radius);
    }

    let at = |x: usize, y: usize| surface[y.min(rows - 1) * columns + x.min(columns - 1)];
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut field = Vec::with_capacity(columns * rows * 4);
    for y in 0..rows {
        for x in 0..columns {
            // 往外、往下坡的方向
            let nx = at(x.saturating_sub(1), y) - at(x + 1, y);
            let ny = at(x, y.saturating_sub(1)) - at(x, y + 1);
            let (nx, ny) = (nx / 2.0, ny / 2.0);
            let length = (1.0 + nx * nx + ny * ny).sqrt();
            let i = y * columns + x;
            field.extend([
                byte(coverage[i]),
                byte(nx / length * 0.5 + 0.5),
                byte(ny / length * 0.5 + 0.5),
                byte(distance[i] / (em * REACH) * 0.5 + 0.5),
            ]);
        }
    }
    field
}

/// 到筆畫邊緣的距離，外面是正的、裡面是負的
fn distance(coverage: &[f32], columns: usize, rows: usize) -> Vec<f32> {
    const FAR: f32 = 1e12;
    let solve = |edge: &dyn Fn(f32) -> f32| {
        let mut grid: Vec<f32> = coverage.iter().map(|&a| edge(a)).collect();
        for x in 0..columns {
            let line: Vec<f32> = (0..rows).map(|y| grid[y * columns + x]).collect();
            for (y, v) in nearest(&line).into_iter().enumerate() {
                grid[y * columns + x] = v;
            }
        }
        for row in grid.chunks_exact_mut(columns) {
            let line = nearest(row);
            row.copy_from_slice(&line);
        }
        grid
    };
    // 邊緣的點依覆蓋率估計距離，才不會有鋸齒
    let outside = solve(&|a| match a {
        a if a <= 0.0 => FAR,
        a => (0.5 - a).max(0.0).powi(2),
    });
    let inside = solve(&|a| match a {
        a if a >= 1.0 => FAR,
        a => (a - 0.5).max(0.0).powi(2),
    });
    outside
        .iter()
        .zip(&inside)
        .map(|(o, i)| o.sqrt() - i.sqrt())
        .collect()
}

/// 一維的平方距離轉換（Felzenszwalb 與 Huttenlocher）
fn nearest(f: &[f32]) -> Vec<f32> {
    let cross = |q: usize, p: usize| {
        let (qf, pf) = (q as f64, p as f64);
        ((f[q] as f64 + qf * qf) - (f[p] as f64 + pf * pf)) / (2.0 * qf - 2.0 * pf)
    };
    let mut hull: Vec<(usize, f64)> = vec![(0, f64::NEG_INFINITY)];
    for q in 1..f.len() {
        let mut from = cross(q, hull[hull.len() - 1].0);
        while from <= hull[hull.len() - 1].1 {
            hull.pop();
            from = cross(q, hull[hull.len() - 1].0);
        }
        hull.push((q, from));
    }
    let mut k = 0;
    (0..f.len())
        .map(|q| {
            while k + 1 < hull.len() && hull[k + 1].1 < q as f64 {
                k += 1;
            }
            let p = hull[k].0;
            let d = q as f32 - p as f32;
            d * d + f[p]
        })
        .collect()
}

fn blur(source: &[f32], columns: usize, rows: usize, radius: usize) -> Vec<f32> {
    let average = |line: &mut dyn Iterator<Item = f32>| -> Vec<f32> {
        let line: Vec<f32> = line.collect();
        let last = line.len() - 1;
        let size = (radius * 2 + 1) as f32;
        (0..line.len())
            .map(|i| {
                (0..=radius * 2)
                    .map(|k| line[(i + k).saturating_sub(radius).min(last)])
                    .sum::<f32>()
                    / size
            })
            .collect()
    };
    let mut out = Vec::with_capacity(source.len());
    for row in source.chunks_exact(columns) {
        out.extend(average(&mut row.iter().copied()));
    }
    for x in 0..columns {
        let column = average(&mut (0..rows).map(|y| out[y * columns + x]));
        for (y, v) in column.into_iter().enumerate() {
            out[y * columns + x] = v;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_short_standalone_numbers_stand_upright() {
        let digits = |s: &str| {
            let units: Vec<u16> = s.encode_utf16().collect();
            let found = upright_digits(&units);
            found
                .into_iter()
                .map(|r| String::from_utf16(&units[r]).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(digits("3時15分のバス"), ["3", "15"]);
        assert!(digits("1999年 A1 3.5 mp3").is_empty());
    }

    #[test]
    fn widening_keeps_the_length_and_leaves_english_alone() {
        // 逐字的時間靠字的位置對應，字數變了就會錯位
        assert_eq!(widen("夜だ!(ね) ok, no~"), "夜だ！（ね） ok, no~");
    }

    #[test]
    fn distance_grows_away_from_the_stroke_on_both_sides() {
        // 中間三格是筆畫；裡外正負相反，玻璃的斜度和陰影才會在對的一邊
        let coverage = [0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0];
        let d = distance(&coverage, 7, 1);
        assert_eq!(d, [2.0, 1.0, -1.0, -2.0, -1.0, 1.0, 2.0]);
    }

    #[test]
    fn slope_points_outward_on_each_side_of_a_stroke() {
        // 方向反了的話，折射和反光會變成凹下去的字
        let (columns, rows) = (60, 60);
        let coverage: Vec<f32> = (0..columns * rows)
            .map(|i| ((18..42).contains(&(i % columns))) as u8 as f32)
            .collect();
        let field = field(&coverage, columns, rows, 100.0);
        let nx = |x: usize| field[(30 * columns + x) * 4 + 1] as i32 - 128;
        assert!(nx(19) < -20, "左緣朝左 {}", nx(19));
        assert!(nx(40) > 20, "右緣朝右 {}", nx(40));
        assert!(nx(29).abs() < 12 && nx(30).abs() < 12, "中間是平的");
    }
}
