//! 戰術介面共用的線條、斜紋和角框，以及視窗和選單現在是不是這種樣子。
//! 圖形全部是自己用線條和色塊畫的。

use crate::{
    fonts::TECH,
    painter::{Mark, Rect},
    text::Style,
};

pub const WHITE: [f32; 3] = [0.93, 0.95, 0.96];
pub const BLACK: [f32; 3] = [0.05, 0.055, 0.06];
/// 唯一的強調色
pub const SIGNAL: [f32; 3] = [0.10, 0.70, 0.93];
/// 警示黃：只用在小面積的標示，像機具上的貼紙
pub const HAZARD: [f32; 3] = [1.0, 0.80, 0.05];
/// 視窗和選單的底色
pub(crate) const GROUND: [f32; 3] = [0.075, 0.082, 0.09];

#[cfg(not(any(test, feature = "testing")))]
mod store {
    use std::sync::atomic::{AtomicBool, Ordering};

    static NOW: AtomicBool = AtomicBool::new(true);

    pub fn get() -> bool {
        NOW.load(Ordering::Relaxed)
    }

    pub fn put(on: bool) {
        NOW.store(on, Ordering::Relaxed);
    }
}

/// 測試同時在好幾個執行緒上跑，各記各的才不會互相影響
#[cfg(any(test, feature = "testing"))]
mod store {
    use std::cell::Cell;

    thread_local!(static NOW: Cell<bool> = const { Cell::new(true) });

    pub fn get() -> bool {
        NOW.get()
    }

    pub fn put(on: bool) {
        NOW.set(on);
    }
}

/// 視窗和選單用戰術介面，還是液態玻璃
pub fn on() -> bool {
    store::get()
}

/// choice 是設定裡的 panels：glass 是液態玻璃，其他都是戰術介面
pub fn set(choice: &str) {
    store::put(choice != "glass");
}

pub fn block(x: f32, y: f32, w: f32, h: f32, color: [f32; 3], alpha: f32) -> Mark {
    Mark::Fill {
        rect: Rect::new(x, y, w.max(0.0), h.max(0.0)),
        radius: 0.0,
        color,
        alpha,
        line: 0.0,
    }
}

pub fn shape(points: Vec<(f32, f32)>, color: [f32; 3], alpha: f32) -> Mark {
    Mark::Shape {
        points,
        color,
        alpha,
    }
}

/// 往右斜的平行四邊形
pub fn slant(x: f32, y: f32, w: f32, h: f32, color: [f32; 3], alpha: f32) -> Mark {
    let lean = h * 0.6;
    let points = vec![(x + lean, y), (x + w + lean, y), (x + w, y + h), (x, y + h)];
    shape(points, color, alpha)
}

/// 一排斜紋，從 x 排到 x + w
pub fn stripes(to: &mut Vec<Mark>, r: Rect, color: [f32; 3], alpha: f32) {
    let step = r.h * 1.15;
    let count = ((r.w - r.h * 0.6) / step).floor().max(0.0) as usize;
    to.extend(
        (0..count).map(|i| slant(r.x + i as f32 * step, r.y, step * 0.52, r.h, color, alpha)),
    );
}

/// 黃底黑斜紋的警示條
pub fn hazard(to: &mut Vec<Mark>, r: Rect, alpha: f32) {
    to.push(block(r.x, r.y, r.w, r.h, HAZARD, alpha));
    let step = r.h * 1.4;
    let count = ((r.w - r.h * 0.6) / step).floor().max(0.0) as usize;
    to.extend((0..count).map(|i| {
        let x = r.x + (i as f32 + 0.3) * step;
        slant(x, r.y, step * 0.45, r.h, BLACK, alpha)
    }));
}

/// 右下角的黃色小三角，(x, y) 是角的位置
pub fn wedge(to: &mut Vec<Mark>, (x, y): (f32, f32), size: f32, alpha: f32) {
    to.push(shape(
        vec![(x, y - size), (x, y), (x - size, y)],
        HAZARD,
        alpha,
    ));
}

/// 像地形圖的等高線，一圈是一個有洞的多邊形；seed 不同，地形就不同
pub fn contours(
    to: &mut Vec<Mark>,
    (x, y): (f32, f32),
    size: f32,
    thick: f32,
    seed: u32,
    alpha: f32,
) {
    const RINGS: usize = 6;
    const STEPS: usize = 72;
    let phase = |i: u32| (seed.rotate_left(i * 7) % 628) as f32 / 100.0;
    for ring in 1..=RINGS {
        let k = ring as f32 / RINGS as f32;
        let edge = |i: usize, out: f32| {
            let turn = std::f32::consts::TAU * (i % STEPS) as f32 / STEPS as f32;
            // 外圈起伏大，裡面慢慢變圓
            let wave = (turn * 2.0 + phase(0)).sin() * 0.16
                + (turn * 3.0 + phase(1) + k).sin() * 0.10
                + (turn * 5.0 + phase(2) - k * 2.0).sin() * 0.05;
            let r = size * k * (1.0 + wave * (0.4 + 0.6 * k)) + out;
            (x + r * turn.cos(), y + r * turn.sin())
        };
        let outer = (0..=STEPS).map(|i| edge(i, thick));
        let inner = (0..=STEPS).rev().map(|i| edge(i, 0.0));
        to.push(shape(outer.chain(inner).collect(), WHITE, alpha));
    }
}

/// 四個角的直角框，out 是離範圍多遠
pub fn brackets(to: &mut Vec<Mark>, r: &Rect, out: f32, long: f32, thick: f32, alpha: f32) {
    let (left, top) = (r.x - out, r.y - out);
    let (right, bottom) = (r.x + r.w + out, r.y + r.h + out);
    for (x, far_x) in [(left, false), (right, true)] {
        for (y, far_y) in [(top, false), (bottom, true)] {
            let wide = if far_x { x - long } else { x };
            let tall = if far_y { y - long } else { y };
            let edge_y = if far_y { y - thick } else { y };
            let edge_x = if far_x { x - thick } else { x };
            to.push(block(wide, edge_y, long, thick, WHITE, alpha));
            // 轉角只畫一次，半透明時才不會比較亮
            let from = if far_y { tall } else { tall + thick };
            to.push(block(edge_x, from, thick, long - thick, WHITE, alpha));
        }
    }
}

pub fn style(size: f32) -> Style {
    Style {
        face: TECH,
        size,
        vertical: false,
        wrap: 10_000.0,
        // 大編號緊一點，小標籤鬆一點才好讀
        spacing: if size > 40.0 { -0.02 } else { 0.04 },
        leading: 0.0,
        center: false,
        trim: false,
    }
}

pub fn word(text: String, size: f32, at: (f32, f32), color: [f32; 3], alpha: f32) -> Mark {
    Mark::Word {
        text,
        style: style(size),
        at,
        color,
        alpha,
    }
}

/// 倒三角的框線
pub fn triangle(to: &mut Vec<Mark>, (x, y): (f32, f32), size: f32, thick: f32, alpha: f32) {
    let r = size / 2.0;
    let corner = |r: f32, i: usize| {
        let turn = (90.0 + 120.0 * i as f32).to_radians();
        (x + r * turn.cos(), y + r * turn.sin())
    };
    // 往內縮 2 倍粗細，邊的寬度才剛好
    let inner = r - thick * 2.0;
    for i in 0..3 {
        let points = vec![
            corner(r, i),
            corner(r, i + 1),
            corner(inner, i + 1),
            corner(inner, i),
        ];
        to.push(shape(points, WHITE, alpha));
    }
}

/// 視窗、選單和卡片共用的底：右邊斜切的亮面、外框和四個角
pub(crate) fn plate(w: f32, h: f32) -> Vec<Mark> {
    let cut = (h * 0.42).min(w * 0.4);
    let mut marks = vec![
        shape(
            vec![(w * 0.7 + cut, 0.0), (w, 0.0), (w, h), (w * 0.7, h)],
            WHITE,
            0.025,
        ),
        Mark::Fill {
            rect: Rect::new(0.5, 0.5, w - 1.0, h - 1.0),
            radius: 0.0,
            color: WHITE,
            alpha: 0.2,
            line: 1.0,
        },
    ];
    brackets(&mut marks, &Rect::new(0.0, 0.0, w, h), 0.0, 14.0, 2.0, 0.9);
    wedge(&mut marks, (w - 5.0, h - 5.0), 6.0, 0.95);
    marks
}
