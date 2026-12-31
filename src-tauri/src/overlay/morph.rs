//! 換樣子的途中：從一張畫面連續地變成另一張。底色的框、封面和兩邊都有的字會移動、縮放過去，
//! 其他的字跟著框走，舊的先離開，新的再進來。

use crate::render::painter::{Anchor, Art, Bar, Mark, Picture, Place, Rect, Sheet, Text};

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
        self.place(scale).rect(&self.frame().0)
    }

    /// 自己的單位換成畫布的
    fn place(&self, scale: f32) -> Place {
        Place {
            x: self.at.0 as f32 / scale,
            y: self.at.1 as f32 / scale,
            zoom: self.picture.scale / scale,
        }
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
    let rects = rects.chain(out.slider.iter_mut().map(|s| &mut s.0));
    for r in rects.chain([&mut out.rect]) {
        r.x += x;
        r.y += y;
    }
    out.opacity *= fade;
    out
}

/// 兩邊都有的字，前面是舊的。正在唱的那句放第一個；
/// 副歌會重複，所以從那句往前、往後數，第幾次出現的對第幾次出現的
fn partners<'a>(a: &Shot<'a>, b: &Shot<'a>) -> Vec<(&'a Text, &'a Text)> {
    let split = |s: &Shot<'a>| {
        let all: &'a [Text] = &s.picture.texts;
        let main = s.main();
        let i = main.and_then(|m| all.iter().position(|t| std::ptr::eq(t, m)));
        (all, i)
    };
    let ((xs, i), (ys, j)) = (split(a), split(b));
    let (mut out, before, after) = match (i, j) {
        (Some(i), Some(j)) => (
            vec![(&xs[i], &ys[j])],
            (&xs[..i], &ys[..j]),
            (&xs[i + 1..], &ys[j + 1..]),
        ),
        _ => (Vec::new(), (&xs[..0], &ys[..0]), (xs, ys)),
    };
    let mut join = |xs: Vec<&'a Text>, mut ys: Vec<&'a Text>| {
        for x in xs {
            if let Some(i) = ys.iter().position(|y| y.text == x.text) {
                out.push((x, ys.remove(i)));
            }
        }
    };
    join(
        before.0.iter().rev().collect(),
        before.1.iter().rev().collect(),
    );
    join(after.0.iter().collect(), after.1.iter().collect());
    out
}

/// 一個標記走到一半的樣子；種類不同就接不起來
fn between(a: &Mark, b: &Mark, k: f32) -> Option<Mark> {
    let mix = |a: f32, b: f32| a + (b - a) * k;
    let blend = |a: &[f32; 3], b: &[f32; 3]| std::array::from_fn(|i| mix(a[i], b[i]));
    match (a, b) {
        (
            Mark::Fill {
                rect,
                radius,
                color,
                alpha,
                line,
            },
            Mark::Fill {
                rect: to_rect,
                radius: to_radius,
                color: to_color,
                alpha: to_alpha,
                line: to_line,
            },
        ) => Some(Mark::Fill {
            rect: rect.mix(to_rect, k),
            radius: mix(*radius, *to_radius),
            color: blend(color, to_color),
            alpha: mix(*alpha, *to_alpha),
            line: mix(*line, *to_line),
        }),
        (
            Mark::Shape {
                points,
                color,
                alpha,
            },
            Mark::Shape {
                points: to_points,
                color: to_color,
                alpha: to_alpha,
            },
        ) if points.len() == to_points.len() => {
            let both = points.iter().zip(to_points);
            Some(Mark::Shape {
                points: both.map(|(p, q)| (mix(p.0, q.0), mix(p.1, q.1))).collect(),
                color: blend(color, to_color),
                alpha: mix(*alpha, *to_alpha),
            })
        }
        _ => None,
    }
}

/// 兩邊都有的封面角框或箭頭，直接從舊的位置走到新的；接不起來時是 None
fn joined(a: &Shot, b: &Shot, on: Anchor, scale: f32, k: f32) -> Option<Sheet> {
    let side = |s: &Shot| -> Option<(Vec<Mark>, f32)> {
        let sheet = s.picture.decor.iter().find(|d| d.on == on)?;
        let own = s.place(scale);
        let mut marks = sheet.marks.clone();
        marks.iter_mut().for_each(|m| m.put(&own));
        Some((marks, sheet.opacity))
    };
    let ((xs, from), (ys, to)) = (side(a)?, side(b)?);
    // 橫的短線變成直的，中間會變成一塊方塊壓到字，各自淡入淡出就好
    let turned = |(x, y): (&Mark, &Mark)| match (x, y) {
        (Mark::Fill { rect: x, .. }, Mark::Fill { rect: y, .. }) => {
            let (flat, tall) = (|r: &Rect| r.w > r.h * 1.5, |r: &Rect| r.h > r.w * 1.5);
            flat(x) && tall(y) || tall(x) && flat(y)
        }
        _ => false,
    };
    if xs.len() != ys.len() || xs.iter().zip(&ys).any(turned) {
        return None;
    }
    let marks: Option<Vec<Mark>> = xs.iter().zip(&ys).map(|(x, y)| between(x, y, k)).collect();
    Some(Sheet {
        clip: Rect::default(),
        opacity: from + (to - from) * k,
        marks: marks?,
        on,
        ..Default::default()
    })
}

/// 一段字從哪裡走到哪裡：中心和字級，單位是畫布的像素
struct Path<'a> {
    from: &'a Text,
    to: &'a Text,
    ends: [((f32, f32), f32); 2],
    sizes: [(f32, f32); 2],
}

/// 範圍從 from 變成 to 時的線條：長的跟著拉長，粗細和小圖形只照 zoom 放大。
/// 離邊緣不到 near 的貼著邊緣，其他的照比例走
fn stretch(mark: &mut Mark, from: &Rect, to: &Rect, zoom: f32, near: f32) {
    let (sx, sy) = (to.w / from.w, to.h / from.h);
    // d 是離開頭多遠，回傳新的距離
    let along = |d: f32, own: f32, now: f32| {
        if d < near {
            d * zoom
        } else if own - d < near {
            now - (own - d) * zoom
        } else {
            d * now / own
        }
    };
    let across = |x: f32| to.x + along(x - from.x, from.w, to.w);
    let down = |y: f32| to.y + along(y - from.y, from.h, to.h);
    let ratio = |r: &Rect| {
        let wide = r.w > from.w * 0.2 || r.w > r.h * 8.0;
        let tall = r.h > from.h * 0.2 || r.h > r.w * 8.0;
        (if wide { sx } else { zoom }, if tall { sy } else { zoom })
    };
    match mark {
        Mark::Fill { rect, radius, .. } => {
            let (kx, ky) = ratio(rect);
            let (x, y) = (across(rect.x + rect.w / 2.0), down(rect.y + rect.h / 2.0));
            let (w, h) = (rect.w * kx, rect.h * ky);
            *rect = Rect::new(x - w / 2.0, y - h / 2.0, w, h);
            *radius *= zoom;
        }
        Mark::Word { at, .. } => *at = (across(at.0), down(at.1)),
        Mark::Shape { points, .. } => {
            let far = f32::MAX;
            let (a, b) = points.iter().fold(((far, far), (-far, -far)), |(a, b), p| {
                ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1)))
            });
            // 整片的亮面跟著拉長，其他的保持形狀
            let (kx, ky) = match b.1 - a.1 > from.h * 0.5 && from.h > 60.0 {
                true => (sx, sy),
                false => (zoom, zoom),
            };
            let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let (x, y) = (across(middle.0), down(middle.1));
            for p in points {
                *p = (x + (p.0 - middle.0) * kx, y + (p.1 - middle.1) * ky);
            }
        }
    }
}

/// 是不是沿著整個框的線
fn hugs(mark: &Mark, frame: &Rect) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < 1.5;
    match mark {
        Mark::Fill { rect, line, .. } => {
            *line > 0.0 && near(rect.w, frame.w) && near(rect.h, frame.h)
        }
        _ => false,
    }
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

    let main = a.main().zip(b.main());
    let paths = partners(a, b).into_iter().filter_map(|(x, y)| {
        if x.style.vertical || y.style.vertical {
            return None;
        }
        let sung = main.is_some_and(|m| std::ptr::eq(m.0, x));
        if !sung && x.style.face != y.style.face {
            return None;
        }
        let sizes = [measure(x), measure(y)];
        let [(xw, xh), (yw, yh)] = sizes;
        // 換行不同時形狀接不起來
        let alike = (xw / xh.max(1.0)) / (yw / yh.max(1.0)).max(0.001);
        let end = |t: &Text, (w, h): (f32, f32), at: (i32, i32)| {
            let k = t.paint.scale;
            let middle = (
                at.0 as f32 + t.at.0 + w * k / 2.0,
                at.1 as f32 + t.at.1 + h * k / 2.0,
            );
            (middle, t.style.size * k)
        };
        (0.9..1.1).contains(&alike).then(|| Path {
            from: x,
            to: y,
            ends: [end(x, sizes[0], a.at), end(y, sizes[1], b.at)],
            sizes,
        })
    });
    let paths: Vec<Path> = paths.collect();
    // 歌詞的顯示範圍，走到一半時在哪裡
    let clip = |path: &Path, i: usize| {
        let at = |t: &Text, at: (i32, i32)| {
            t.paint.clip[i] + if i % 2 == 0 { at.0 } else { at.1 } as f32
        };
        mix(at(path.from, a.at), at(path.to, b.at))
    };
    // 只有一邊有的字跟著同一疊裡最近的字走，才不會和別句錯開或疊在一起
    let beside = |t: &Text, side: usize| -> Option<Text> {
        let shot = [a, b][side];
        let own = |p: &Path| [p.from, p.to][side].paint.clip;
        let y = shot.at.1 as f32 + t.at.1 + measure(t).1 * t.paint.scale / 2.0;
        let far = |p: &Path| (p.ends[side].0 .1 - y).abs();
        let near = paths.iter().filter(|p| own(p) == t.paint.clip);
        let path = near.min_by(|p, q| far(p).total_cmp(&far(q)))?;
        let [(p, big), (q, small)] = path.ends;
        let (from, size) = path.ends[side];
        let zoom = mix(big, small) / size;
        let mut out = t.clone();
        out.at = (
            mix(p.0, q.0) + (shot.at.0 as f32 + t.at.0 - from.0) * zoom,
            mix(p.1, q.1) + (shot.at.1 as f32 + t.at.1 - from.1) * zoom,
        );
        out.paint.scale *= zoom;
        out.paint.opacity *= [leave, enter][side];
        out.paint.clip = std::array::from_fn(|i| clip(path, i));
        let fades = [path.from.paint.fade, path.to.paint.fade];
        out.paint.fade = std::array::from_fn(|i| mix(fades[0][i], fades[1][i]));
        Some(out)
    };
    // 兩邊的背景不一樣，途中用一般樣式；一開始還是玻璃，慢慢變過去
    let plain = (k / 0.6).clamp(0.0, 1.0);
    let mut texts: Vec<Text> = Vec::new();
    for t in from
        .texts
        .iter()
        .filter(|t| !paths.iter().any(|p| std::ptr::eq(*t, p.from)))
    {
        let t = beside(t, 0).unwrap_or_else(|| carried(t, &place_a, (scale, from.scale), leave));
        frost(t, plain, &mut texts);
    }
    for t in to
        .texts
        .iter()
        .filter(|t| !paths.iter().any(|p| std::ptr::eq(*t, p.to)))
    {
        let t = beside(t, 1).unwrap_or_else(|| carried(t, &place_b, (scale, scale), enter));
        let mut t = t;
        t.paint.glass = false;
        texts.push(t);
    }
    // 正在唱的那句最後畫，疊在最上面
    for path in paths.iter().rev() {
        let (x, y) = (path.from, path.to);
        let [(p, big), (q, small)] = path.ends;
        // 用大的那個縮小，字才不會糊
        let (base, (w, h)) = if big > small {
            (x, path.sizes[0])
        } else {
            (y, path.sizes[1])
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
        line.paint.dim = mix(x.paint.dim, y.paint.dim);
        line.paint.stroke = mix(x.paint.stroke, y.paint.stroke);
        line.paint.shadow = mix(x.paint.shadow, y.paint.shadow);
        line.paint.ground = std::array::from_fn(|i| mix(x.paint.ground[i], y.paint.ground[i]));
        line.paint.blur = mix(x.paint.blur, y.paint.blur);
        line.paint.panel = mix(x.paint.panel, y.paint.panel);
        line.paint.glass = x.paint.glass;
        // 歌詞邊緣的淡出範圍也一起走
        line.paint.clip = std::array::from_fn(|i| clip(path, i));
        line.paint.fade = std::array::from_fn(|i| mix(x.paint.fade[i], y.paint.fade[i]));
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
            round: art.round,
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
                round: mix(x.round, y.round),
                rect: shift(a, &x.rect).mix(&shift(b, &y.rect), k),
                opacity: mix(x.opacity, y.opacity),
            })
        }
        (Some(x), None) => Some(zoomed(x, &place_a, leave)),
        (None, Some(y)) => Some(zoomed(y, &place_b, enter)),
        _ => None,
    };
    // 字不會跟著縮放，途中先收掉；線條和色塊跟著框走
    let sung = paths
        .iter()
        .find(|p| main.is_some_and(|m| std::ptr::eq(m.0, p.from)));
    // 標記原本在一段字或封面的旁邊，那個東西現在到哪裡，標記就到哪裡
    let place_of = |on: Anchor, shot: &Shot, side: usize| {
        let own = shot.picture;
        match on {
            Anchor::Frame | Anchor::Head | Anchor::Time | Anchor::Foot => None,
            Anchor::Art => {
                let (own, now) = (own.art?.rect, art?.rect);
                (from.art.is_some() && to.art.is_some() && own.w > 0.0).then(|| {
                    let zoom = now.w / own.w;
                    Place {
                        x: now.x - own.x * zoom,
                        y: now.y - own.y * zoom,
                        zoom,
                    }
                })
            }
            Anchor::Line => {
                let ends = sung?.ends;
                let ((x, y), size) = ends[side];
                let zoom = mix(ends[0].1, ends[1].1) / size;
                let now = (
                    mix(ends[0].0 .0, ends[1].0 .0),
                    mix(ends[0].0 .1, ends[1].0 .1),
                );
                Some(Place {
                    x: (now.0 - (x - shot.at.0 as f32) * zoom) / scale,
                    y: (now.1 - (y - shot.at.1 as f32) * zoom) / scale,
                    zoom: zoom * own.scale / scale,
                })
            }
        }
    };
    let shared = [
        (Anchor::Art, from.art.is_some() && to.art.is_some()),
        (Anchor::Line, sung.is_some()),
    ];
    let shared: Vec<Sheet> = shared
        .into_iter()
        .filter(|s| s.1)
        .filter_map(|(on, _)| joined(a, b, on, scale, k))
        .map(|sheet| Sheet {
            clip: frame,
            ..sheet
        })
        .collect();
    let cut = mix(from.cut * from.scale / scale, to.cut);
    let mut decor = Vec::new();
    for (shot, side, follow, share, words) in [
        (a, 0, &place_a, leave, 1.0 - k * 3.0),
        (b, 1, &place_b, enter, k * 3.0 - 2.0),
    ] {
        let sheets = &shot.picture.decor;
        // 接起來的是每種的第一疊，其他的照樣自己走
        let first = |s: &Sheet| sheets.iter().find(|o| o.on == s.on);
        let taken = |s: &Sheet| {
            shared.iter().any(|o| o.on == s.on) && first(s).is_some_and(|o| std::ptr::eq(o, s))
        };
        for sheet in sheets.iter().filter(|s| !taken(s)) {
            let mut sheet = sheet.clone();
            let place = place_of(sheet.on, shot, side).unwrap_or(*follow);
            // 兩邊都有的標籤和時間軸從舊的範圍走到新的，不會變成兩排
            let other = if side == 0 { b } else { a };
            let same = |s: &&Sheet| s.on == sheet.on && s.span.w > 0.0 && s.span.h > 0.0;
            let twin: Option<&Sheet> = other.picture.decor.iter().find(same);
            let twin = twin.filter(|_| same(&&sheet));
            let own = shot.frame().0;
            // 刻度照比例走，標籤貼著兩端
            let edge = match sheet.on {
                Anchor::Time => 0.0,
                _ => sheet.span.w * 0.35,
            };
            let (from, to, zoom, near) = match twin {
                Some(twin) => {
                    let (x, y) = (
                        shot.place(scale).rect(&sheet.span),
                        other.place(scale).rect(&twin.span),
                    );
                    let now = if side == 0 {
                        x.mix(&y, k)
                    } else {
                        y.mix(&x, k)
                    };
                    (sheet.span, now, now.h / sheet.span.h, edge)
                }
                // 只有一邊有的標籤，整排照框的比例放，裡面照自己的大小縮放
                None if sheet.span.w > 0.0 && sheet.span.h > 0.0 => {
                    let r = sheet.span;
                    let (sx, sy) = (frame.w / own.w, frame.h / own.h);
                    let zoom = sx.min(sy).clamp(0.4, 2.5);
                    let now = Rect::new(
                        frame.x + (r.x - own.x) * sx,
                        frame.y + (r.y - own.y) * sy,
                        r.w * sx,
                        r.h * zoom,
                    );
                    (r, now, zoom, edge)
                }
                None => {
                    // 斜切的角會慢慢變直，貼著它的線一起縮
                    let zoom = match shot.picture.cut {
                        c if c > 0.0 => cut / c,
                        _ => (frame.w / own.w).min(frame.h / own.h).clamp(0.4, 2.5),
                    };
                    (own, frame, zoom, 24.0)
                }
            };
            for m in &mut sheet.marks {
                // 玻璃邊緣的亮線就是框本身，照著框走才不會多出一條
                if sheet.on == Anchor::Frame && hugs(m, &own) {
                    if let Mark::Fill {
                        rect, radius: r, ..
                    } = m
                    {
                        *rect =
                            Rect::new(frame.x + 0.5, frame.y + 0.5, frame.w - 1.0, frame.h - 1.0);
                        *r = (radius - 0.5).max(0.0);
                    }
                    continue;
                }
                match sheet.on {
                    Anchor::Art | Anchor::Line => m.put(&place),
                    _ => stretch(m, &from, &to, zoom, near),
                }
                if let Mark::Word { style, .. } = m {
                    // 標籤上的字和標籤一起縮放
                    style.size *= zoom;
                    if sheet.on == Anchor::Frame {
                        m.fade(words.max(0.0));
                    }
                }
            }
            sheet.clip = frame;
            sheet.opacity *= share;
            decor.push(sheet);
        }
    }
    decor.extend(shared);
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
        cut,
        art,
        past: to.past,
        decor,
        sharp: to.sharp,
        soft: mix(from.soft, to.soft),
        // 後面的畫面只有一開始有，慢慢變成一般的底色
        frost: from.frost * (1.0 - plain),
        veil: from.veil,
        tint: from.tint,
        texts,
        bar,
        corners: (from.corners.0 * from.opacity * controls, from.corners.1),
        ..Default::default()
    }
}
