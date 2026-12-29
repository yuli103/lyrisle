//! 換樣子的途中：從一張畫面連續地變成另一張。底色的框、封面和正在唱的那句會移動、縮放過去，
//! 其他的字跟著框走，舊的先離開，新的再進來。

use crate::render::painter::{Art, Bar, Mark, Picture, Place, Rect, Text};

pub const LENGTH: f64 = 0.62;

/// 一張畫面，以及它在畫布上的位置（實際像素）
pub struct Shot<'a> {
    pub picture: &'a Picture,
    pub at: (i32, i32),
    /// 正在唱的那句
    pub line: &'a str,
}

impl Shot<'_> {
    /// 底色的範圍；單位是畫面自己的
    fn frame(&self) -> (Rect, f32) {
        let p = self.picture;
        let (w, h) = (p.size.0 as f32 / p.scale, p.size.1 as f32 / p.scale);
        p.frame.unwrap_or((Rect::new(0.0, 0.0, w, h), p.radius))
    }

    /// 移到畫布上，單位是畫布的
    fn outer(&self, scale: f32) -> Rect {
        let own = Place {
            x: self.at.0 as f32 / scale,
            y: self.at.1 as f32 / scale,
            zoom: self.picture.scale / scale,
        };
        own.rect(&self.frame().0)
    }

    /// 框變成 to 時，裡面的東西要怎麼跟著走
    fn follow(&self, to: &Rect, drift: f32) -> Place {
        let from = self.frame().0;
        // 縮得太小會變成一個點，留一點大小比較好看
        let zoom = (to.w / from.w).min(to.h / from.h).max(0.3);
        Place {
            x: to.x + to.w / 2.0 - (from.x + from.w / 2.0) * zoom,
            y: to.y + to.h / 2.0 - (from.y + from.h / 2.0) * zoom + drift,
            zoom,
        }
    }

    fn main(&self) -> Option<&Text> {
        let same = self.picture.texts.iter().filter(|t| t.text == self.line);
        same.max_by(|a, b| a.paint.opacity.total_cmp(&b.paint.opacity))
    }
}

/// 走了多少，0 到 1；慢慢起步，再慢慢停下來。占滿螢幕時移動的距離很長，
/// 一開始就全速的話，前幾張之間會差太多，看起來像掉了幾張
pub fn eased(since: f64) -> f32 {
    let x = (since / LENGTH).clamp(0.0, 1.0);
    (1.0 - (1.0 - x.powf(1.5)).powi(3)) as f32
}

fn carried(text: &Text, place: &Place, px: (f32, f32), fade: f32) -> Text {
    let mut out = text.clone();
    let (x, y) = (place.x * px.0, place.y * px.0);
    // 從畫面自己的像素換成畫布的
    let zoom = place.zoom * px.0 / px.1;
    out.at = (text.at.0 * zoom + x, text.at.1 * zoom + y);
    out.paint.scale *= zoom;
    out.paint.opacity *= fade;
    let shift = [x, y, x, y];
    out.paint.clip = std::array::from_fn(|i| text.paint.clip[i] * zoom + shift[i]);
    out
}

/// 玻璃的字變成一般樣式，走了 k。一般的疊在上面，兩層合起來一直一樣濃，不會中途變淡
pub fn frost(mut text: Text, k: f32, out: &mut Vec<Text>) {
    if text.paint.glass && k < 1.0 {
        let mut glass = text.clone();
        let whole = text.paint.opacity;
        glass.paint.opacity = whole * (1.0 - k) / (1.0 - whole * k).max(0.001);
        out.push(glass);
        text.paint.opacity *= k;
    }
    text.paint.glass = false;
    if text.paint.opacity > 0.0 || k >= 1.0 {
        out.push(text);
    }
}

fn moved(bar: &Bar, (x, y): (f32, f32), fade: f32) -> Bar {
    let mut out = bar.clone();
    let rects = out.labels.iter_mut().map(|l| &mut l.rect);
    let rects = rects.chain(out.buttons.iter_mut().map(|b| &mut b.rect));
    for r in rects.chain([&mut out.rect]) {
        r.x += x;
        r.y += y;
    }
    out.opacity *= fade;
    out
}

/// k 是走了多少；measure 量文字的寬和高
pub fn blend(
    a: &Shot,
    b: &Shot,
    size: (u32, u32),
    k: f32,
    measure: impl Fn(&Text) -> (f32, f32),
) -> Picture {
    let (from, to) = (a.picture, b.picture);
    let scale = to.scale;
    let mix = |a: f32, b: f32| a + (b - a) * k;
    let (start, end) = (a.outer(scale), b.outer(scale));
    let frame = start.mix(&end, k);
    let radius = mix(a.frame().1 * from.scale / scale, b.frame().1);
    // 舊的淡掉多少，新的就補上多少；中間都變淡的話，看起來像閃一下
    let enter = ((k - 0.1) / 0.6).clamp(0.0, 1.0);
    let leave = 1.0 - enter;
    // 兩邊的框一樣大時也要看得出在移動
    let still = (start.w - end.w).abs() + (start.h - end.h).abs() < 8.0;
    let drift = if still {
        frame.h.min(600.0) * 0.12
    } else {
        0.0
    };
    let place_a = a.follow(&frame, -drift * k);
    let place_b = b.follow(&frame, drift * (1.0 - k));

    let pair = a.main().zip(b.main()).and_then(|(x, y)| {
        let ((xw, xh), (yw, yh)) = (measure(x), measure(y));
        // 換行不同或方向不同時形狀接不起來
        let alike = (xw / xh.max(1.0)) / (yw / yh.max(1.0)).max(0.001);
        (!x.style.vertical && !y.style.vertical && (0.9..1.1).contains(&alike)).then_some((
            x,
            y,
            (xw, xh),
            (yw, yh),
        ))
    });
    // 兩邊的背景不一樣，途中用一般樣式；一開始還是玻璃，慢慢變過去
    let plain = (k / 0.6).clamp(0.0, 1.0);
    let mut texts: Vec<Text> = Vec::new();
    for t in from
        .texts
        .iter()
        .filter(|t| pair.is_none_or(|p| !std::ptr::eq(*t, p.0)))
    {
        let t = carried(t, &place_a, (scale, from.scale), leave);
        frost(t, plain, &mut texts);
    }
    for t in to
        .texts
        .iter()
        .filter(|t| pair.is_none_or(|p| !std::ptr::eq(*t, p.1)))
    {
        let mut t = carried(t, &place_b, (scale, scale), enter);
        t.paint.glass = false;
        texts.push(t);
    }
    if let Some((x, y, x_size, y_size)) = pair {
        let middle = |t: &Text, (w, h): (f32, f32), at: (i32, i32)| {
            let k = t.paint.scale;
            (
                at.0 as f32 + t.at.0 + w * k / 2.0,
                at.1 as f32 + t.at.1 + h * k / 2.0,
            )
        };
        let (p, q) = (middle(x, x_size, a.at), middle(y, y_size, b.at));
        let (big, small) = (x.style.size * x.paint.scale, y.style.size * y.paint.scale);
        // 用大的那個縮小，字才不會糊
        let (base, (w, h)) = if big > small {
            (x, x_size)
        } else {
            (y, y_size)
        };
        let zoom = mix(big, small) / base.style.size;
        let mut line = base.clone();
        line.at = (
            mix(p.0, q.0) - w * zoom / 2.0,
            mix(p.1, q.1) - h * zoom / 2.0,
        );
        line.paint = y.paint;
        line.paint.scale = zoom;
        line.paint.opacity = mix(x.paint.opacity, y.paint.opacity);
        line.paint.stroke = mix(x.paint.stroke, y.paint.stroke);
        line.paint.shadow = mix(x.paint.shadow, y.paint.shadow);
        line.paint.ground = std::array::from_fn(|i| mix(x.paint.ground[i], y.paint.ground[i]));
        line.paint.panel = mix(x.paint.panel, y.paint.panel);
        line.paint.glass = x.paint.glass;
        line.paint.clip = [0.0, 0.0, f32::MAX, f32::MAX];
        line.paint.fade = [0.0; 4];
        frost(line, plain, &mut texts);
        // 到了要用自己的大小畫，形狀先留著
        let mut own = y.clone();
        own.paint.opacity = 0.0;
        own.paint.glass = false;
        texts.push(own);
    }
    let zoomed = |art: &Art, place: &Place, own: f32| {
        let place = Place {
            zoom: place.zoom,
            ..*place
        };
        Art {
            rect: place.rect(&art.rect),
            opacity: art.opacity * own,
        }
    };
    let art = match (&from.art, &to.art) {
        (Some(x), Some(y)) => {
            let shift = |s: &Shot, r: &Rect| {
                let own = Place {
                    x: s.at.0 as f32 / scale,
                    y: s.at.1 as f32 / scale,
                    zoom: s.picture.scale / scale,
                };
                own.rect(r)
            };
            Some(Art {
                rect: shift(a, &x.rect).mix(&shift(b, &y.rect), k),
                opacity: mix(x.opacity, y.opacity),
            })
        }
        (Some(x), None) => Some(zoomed(x, &place_a, leave)),
        (None, Some(y)) => Some(zoomed(y, &place_b, enter)),
        _ => None,
    };
    // 字不會跟著縮放，途中先收掉；線條和色塊跟著框走
    let mut decor = Vec::new();
    for (sheets, place, share, words) in [
        (&from.decor, &place_a, 1.0 - k, 1.0 - k * 3.0),
        (&to.decor, &place_b, enter, k * 3.0 - 2.0),
    ] {
        for sheet in sheets {
            let mut sheet = sheet.clone();
            for m in &mut sheet.marks {
                m.put(place);
                if matches!(m, Mark::Word { .. }) {
                    m.fade(words.max(0.0));
                }
            }
            sheet.clip = frame;
            sheet.opacity *= share;
            decor.push(sheet);
        }
    }
    // 工具列和角框很快淡掉，不是突然不見；新的到了才進來
    let controls = (1.0 - k * 3.0).max(0.0);
    let bar = from.bar.as_ref().filter(|_| controls > 0.0).map(|bar| {
        let own = (a.at.0 as f32 / from.scale, a.at.1 as f32 / from.scale);
        moved(bar, own, controls)
    });
    // 原本折射的是自己畫的背景，變成一般樣式之前都要繼續
    let refract = from.refract && texts.iter().any(|t| t.paint.glass);
    Picture {
        size,
        scale,
        refract,
        color: std::array::from_fn(|i| mix(from.color[i], to.color[i])),
        ground: std::array::from_fn(|i| mix(from.ground[i], to.ground[i])),
        panel: mix(from.panel * from.opacity, to.panel * to.opacity),
        backdrop: mix(from.backdrop * from.opacity, to.backdrop * to.opacity),
        opacity: 1.0,
        frame: Some((frame, radius)),
        radius,
        art,
        past: to.past,
        decor,
        sharp: to.sharp,
        texts,
        bar,
        corners: (from.corners.0 * from.opacity * controls, from.corners.1),
        ..Default::default()
    }
}
