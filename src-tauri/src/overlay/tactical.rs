//! 戰術介面：像終端機的儀表一樣，用細線、斜紋、編號和角框標出歌曲與正在唱的那句。
//! 圖形全部是自己用線條和色塊畫的。只算位置，單位是縮放前的 px；
//! 除了換歌和換句，只有時間往前走時才會變，暫停時不用重畫。

use crate::render::{
    fonts::TECH,
    painter::{Mark, Rect, Sheet},
    text::Style,
    tween::Tween,
};

const WHITE: [f32; 3] = [0.93, 0.95, 0.96];
const BLACK: [f32; 3] = [0.05, 0.055, 0.06];
/// 歌詞是白色時，唯一的強調色
const SIGNAL: [f32; 3] = [0.10, 0.70, 0.93];
/// 換歌時線條伸展開來多久
const BOOT: f64 = 0.9;

/// 正在唱的那句在哪裡；換句時新舊兩句各有一個
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// 字的範圍
    pub rect: Rect,
    pub focus: f32,
}

/// 畫面上的東西在哪裡，以及要寫出來的數字
pub struct Panel<'a> {
    pub w: f32,
    pub h: f32,
    pub full: bool,
    pub vertical: bool,
    /// 全螢幕時跟著螢幕變大
    pub grow: f32,
    /// 底色有多深；小視窗沒有底色時，只留下目前這句的標記
    pub solid: f32,
    /// 內容的下緣，工具列一直都在的時候要讓開
    pub floor: f32,
    /// 歌詞的範圍
    pub stage: Rect,
    pub art: Option<Rect>,
    /// 封面下面和歌名之間有多少空間，沒有就是 0
    pub under: f32,
    pub targets: &'a [Target],
    pub color: [f32; 3],
    pub playing: bool,
    /// 播到第幾秒、全長幾秒
    pub time: (f64, f64),
    /// 第幾句、總共幾句
    pub line: (usize, usize),
    /// 每一句開始的時間，畫成時間軸上的刻度
    pub starts: &'a [f64],
    /// 一個實際像素有多長，時間軸沒前進就不用重畫
    pub pixel: f32,
}

#[derive(Default)]
pub struct Tactical {
    song: String,
    /// 從歌名算出來的編號
    code: u32,
    boot: Tween,
    there: Tween,
}

fn hash(text: &str) -> u32 {
    text.bytes()
        .fold(0x811C_9DC5, |n, b| (n ^ b as u32).wrapping_mul(0x0100_0193))
}

/// 有顏色的歌詞就用它當強調色，畫面上才不會有兩種顏色
pub fn accent(ink: [f32; 3]) -> [f32; 3] {
    let most = ink.iter().fold(0.0f32, |a, &b| a.max(b));
    let least = ink.iter().fold(1.0f32, |a, &b| a.min(b));
    // 慢慢換過去，換歌時顏色才不會跳
    let k = ((most - least) / 0.12).clamp(0.0, 1.0);
    std::array::from_fn(|i| SIGNAL[i] + (ink[i] - SIGNAL[i]) * k)
}

fn block(x: f32, y: f32, w: f32, h: f32, color: [f32; 3], alpha: f32) -> Mark {
    Mark::Fill {
        rect: Rect::new(x, y, w.max(0.0), h.max(0.0)),
        radius: 0.0,
        color,
        alpha,
        line: 0.0,
    }
}

fn shape(points: Vec<(f32, f32)>, color: [f32; 3], alpha: f32) -> Mark {
    Mark::Shape {
        points,
        color,
        alpha,
    }
}

/// 往右斜的平行四邊形
fn slant(x: f32, y: f32, w: f32, h: f32, color: [f32; 3], alpha: f32) -> Mark {
    let lean = h * 0.6;
    let points = vec![(x + lean, y), (x + w + lean, y), (x + w, y + h), (x, y + h)];
    shape(points, color, alpha)
}

/// 一排斜紋，從 x 排到 x + w
fn stripes(to: &mut Vec<Mark>, r: Rect, color: [f32; 3], alpha: f32) {
    let step = r.h * 1.15;
    let count = ((r.w - r.h * 0.6) / step).floor().max(0.0) as usize;
    to.extend(
        (0..count).map(|i| slant(r.x + i as f32 * step, r.y, step * 0.52, r.h, color, alpha)),
    );
}

/// 四個角的直角框，out 是離範圍多遠
fn brackets(to: &mut Vec<Mark>, r: &Rect, out: f32, long: f32, thick: f32, alpha: f32) {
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

fn style(size: f32) -> Style {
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

fn word(text: String, size: f32, at: (f32, f32), color: [f32; 3], alpha: f32) -> Mark {
    Mark::Word {
        text,
        style: style(size),
        at,
        color,
        alpha,
    }
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// 量字的寬和高
type Measure<'a> = &'a dyn Fn(&str, &Style) -> (f32, f32);

impl Tactical {
    /// 每張畫面先呼叫一次
    pub fn step(&mut self, on: bool, song: &str, now: f64) {
        self.there.go(on as u8 as f32, now, 0.4);
        if song != self.song {
            self.song = song.into();
            self.code = hash(song);
            self.boot = Tween::default();
            self.boot.go(1.0, now, BOOT);
        }
    }

    pub fn moving(&self, now: f64) -> bool {
        self.there.moving(now) || self.there.get(now) > 0.0 && self.boot.moving(now)
    }

    pub fn there(&self, now: f64) -> f32 {
        self.there.get(now)
    }

    /// 像器材編號的歌曲代號
    fn label(&self) -> String {
        format!("{:02X}-{:04}", self.code >> 24, self.code % 10_000)
    }

    pub fn sheet(&self, p: &Panel, opacity: f32, now: f64, measure: Measure) -> Option<Sheet> {
        let opacity = opacity * self.there.get(now);
        if opacity <= 0.0 {
            return None;
        }
        let boot = match self.song.is_empty() {
            true => 1.0,
            false => self.boot.get(now),
        };
        let hot = accent(p.color);
        let mut marks = Vec::new();
        if p.full {
            self.screen(&mut marks, p, boot, hot, measure);
        } else {
            self.window(&mut marks, p, boot, hot, measure);
        }
        if let Some(art) = &p.art {
            self.cover(&mut marks, p, art, boot, hot);
        }
        for t in p.targets.iter().filter(|t| t.focus > 0.0) {
            target(&mut marks, p, t, hot);
        }
        Some(Sheet {
            clip: Rect::new(0.0, 0.0, p.w, p.h),
            opacity,
            marks,
        })
    }

    /// 占滿螢幕時：格線、大三角、上面的標籤和下面的時間軸
    fn screen(&self, to: &mut Vec<Mark>, p: &Panel, boot: f32, hot: [f32; 3], measure: Measure) {
        let (w, h, u) = (p.w, p.h, p.grow);
        let side = w * 0.05;
        // 右邊斜切的暗面和倒三角，像地圖上的區塊
        let cut = h * 0.42;
        to.push(shape(
            vec![(w * 0.74 + cut, 0.0), (w, 0.0), (w, h), (w * 0.74, h)],
            WHITE,
            0.022,
        ));
        // 放在右上角，邊線才不會穿過歌詞
        let (cx, cy, size) = (w * 0.885, h * 0.2, w.min(h) * 0.27);
        for (k, alpha) in [(1.0, 0.09), (0.72, 0.05)] {
            triangle(to, (cx, cy), size * k * (0.9 + 0.1 * boot), 0.6 * u, alpha);
        }
        // 十字格點
        let step = w.max(h) / 12.0;
        let arm = 1.6 * u;
        let thin = 0.45 * u;
        let (across, down) = ((w / step) as usize, (h / step) as usize);
        for i in 0..=across {
            for j in 0..=down {
                let (x, y) = ((i as f32 + 0.5) * step, (j as f32 + 0.5) * step);
                // 封面上不畫
                if p.art.is_some_and(|a| a.zoom(1.05).contains(x, y)) {
                    continue;
                }
                to.push(block(x - arm, y - thin / 2.0, arm * 2.0, thin, WHITE, 0.13));
                to.push(block(x - thin / 2.0, y - arm, thin, arm * 2.0, WHITE, 0.13));
            }
        }

        // 上面：狀態標籤、細線、斜紋、代號
        let top = h * 0.03;
        let small = 6.4 * u;
        let tall = 10.5 * u;
        let state = if p.playing { "NOW PLAYING" } else { "STANDBY" };
        let (tw, th) = measure(state, &style(small));
        let tag = tw + 9.0 * u;
        let lit = if p.playing { hot } else { WHITE };
        to.push(slant(side, top, tag * boot, tall, lit, 0.95 * boot));
        let at = (
            side + tall * 0.3 + (tag - tw) / 2.0,
            top + (tall - th) / 2.0,
        );
        to.push(word(state.into(), small, at, BLACK, boot));
        let code = format!("TRACK {}", self.label());
        let (cw, ch) = measure(&code, &style(small));
        let right = w - side;
        let at = (right - cw, top + (tall - ch) / 2.0);
        to.push(word(code, small, at, WHITE, 0.7 * boot));
        let band = Rect::new(
            right - cw - 46.0 * u,
            top + tall * 0.28,
            40.0 * u,
            tall * 0.44,
        );
        stripes(to, band, WHITE, 0.4 * boot);
        let from = side + tag + tall * 0.6 + 6.0 * u;
        let long = (band.x - 6.0 * u - from).max(0.0) * boot;
        to.push(block(from, top + tall / 2.0, long, 0.45 * u, WHITE, 0.22));

        // 右下角的大編號；直式的歌詞從右邊排，改放左邊
        let base = h - 11.0;
        let big = w.min(h) * 0.3;
        if p.line.1 > 0 {
            let number = format!("{:02}", p.line.0);
            let (nw, nh) = measure(&number, &style(big));
            let x = if p.vertical { p.stage.x } else { right - nw };
            to.push(word(
                number,
                big,
                (x, base - 9.0 * u - nh),
                WHITE,
                0.065 * boot,
            ));
            let count = format!("LINE {:02} / {:02}", p.line.0, p.line.1);
            let (lw, lh) = measure(&count, &style(small));
            let at = (right - lw, base - 4.0 * u - lh);
            to.push(word(count, small, at, WHITE, 0.7 * boot));
        }
        let time = format!("{} / {}", clock(p.time.0), clock(p.time.1));
        let (_, lh) = measure(&time, &style(small));
        let at = (side, base - 4.0 * u - lh);
        to.push(word(time, small, at, WHITE, 0.7 * boot));
        timeline(to, p, (side, base, (right - side) * boot), u, hot);
    }

    /// 小視窗：只在邊緣加上斜紋、代號和刻度
    fn window(&self, to: &mut Vec<Mark>, p: &Panel, boot: f32, hot: [f32; 3], measure: Measure) {
        let seen = p.solid.min(1.0) * boot;
        if seen <= 0.0 || p.h < 110.0 {
            return;
        }
        let (w, h) = (p.w, p.floor);
        let cut = h * 0.42;
        to.push(shape(
            vec![(w * 0.72 + cut, 0.0), (w, 0.0), (w, h), (w * 0.72, h)],
            WHITE,
            0.03 * seen,
        ));
        // 太矮的時候會擠在歌詞後面，就不放
        if p.line.1 > 0 && h >= 160.0 {
            let big = (h * 0.62).min(w * 0.42);
            let number = format!("{:02}", p.line.0);
            let (nw, nh) = measure(&number, &style(big));
            let x = if p.vertical { 12.0 } else { w - nw - 20.0 };
            to.push(word(number, big, (x, h - nh * 0.94), WHITE, 0.07 * seen));
        }
        // 右緣的刻度，亮的那格是歌曲播到哪裡
        let (from, long) = (24.0, h - 48.0);
        let count = (long / 7.0).max(1.0) as usize;
        let done = part(p.time.0, p.time.1);
        for i in 0..=count {
            let y = from + long * i as f32 / count as f32;
            let wide = if i % 5 == 0 { 6.0 } else { 3.0 };
            to.push(block(w - 5.0 - wide, y, wide, 1.0, WHITE, 0.3 * seen));
        }
        let y = from + ((long * done) / p.pixel).round() * p.pixel;
        let tip = w - 13.0;
        to.push(shape(
            vec![(tip, y + 0.5), (tip - 5.0, y - 3.0), (tip - 5.0, y + 4.0)],
            hot,
            seen,
        ));
        // 上緣的代號；放不下就只留斜紋
        let label = match p.line.1 {
            0 => self.label(),
            _ => format!("{}  {:02}/{:02}", self.label(), p.line.0, p.line.1),
        };
        let (lw, lh) = measure(&label, &style(8.5));
        let right = w - 24.0;
        let middle = 9.5;
        if lw + 100.0 < w {
            let at = (right - lw, middle - lh / 2.0);
            to.push(word(label, 8.5, at, WHITE, 0.62 * seen));
        }
        let at = Rect::new(24.0, middle - 2.0, 34.0, 4.0);
        stripes(to, at, hot, 0.9 * seen);
    }

    /// 封面：外面的角框，以及下緣的色條、斜紋和條碼
    fn cover(&self, to: &mut Vec<Mark>, p: &Panel, art: &Rect, boot: f32, hot: [f32; 3]) {
        if art.w < 40.0 {
            return;
        }
        let u = p.grow;
        let long = art.w * 0.07;
        let out = if p.full { 4.0 * u } else { 3.0 };
        let out = out + (1.0 - boot) * long * 0.5;
        brackets(to, art, out, long, (0.7 * u).max(1.0), 0.8 * boot);
        if p.under < 8.0 || art.w < 90.0 {
            return;
        }
        // 角框和歌名的中間
        let high = (p.under * 0.16).clamp(2.0, 3.2 * u);
        let y = art.y + art.h + out + (p.under - out - high) * 0.42;
        to.push(block(art.x, y, art.w * 0.2 * boot, high, hot, 1.0));
        let line = (0.45 * u).max(1.0);
        let from = art.x + art.w * 0.22;
        let mid = y + (high - line) / 2.0;
        to.push(block(from, mid, art.w * 0.44 * boot, line, WHITE, 0.35));
        // 條碼由代號決定，每首歌不一樣
        let mut x = art.x + art.w * 0.68;
        let end = art.x + art.w;
        let unit = art.w * 0.0045;
        let mut bits = self.code | 1;
        while x < end - unit * 2.0 {
            let wide = unit * (1 + bits % 3) as f32;
            to.push(block(
                x,
                y - high * 0.6,
                wide.min(end - x),
                high * 2.2,
                WHITE,
                0.7 * boot,
            ));
            x += wide + unit * (1 + (bits >> 2) % 3) as f32;
            bits = bits.rotate_right(5).wrapping_mul(0x9E37_79B1);
        }
    }
}

fn part(at: f64, whole: f64) -> f32 {
    if whole > 0.0 {
        (at / whole).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// 倒三角的框線
fn triangle(to: &mut Vec<Mark>, (x, y): (f32, f32), size: f32, thick: f32, alpha: f32) {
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

/// 時間軸：每一句是一個刻度
fn timeline(to: &mut Vec<Mark>, p: &Panel, (x, y, long): (f32, f32, f32), u: f32, hot: [f32; 3]) {
    let thin = 0.45 * u;
    to.push(block(x, y, long, thin, WHITE, 0.3));
    for start in p.starts {
        let at = x + long * part(*start, p.time.1);
        let past = *start <= p.time.0;
        let alpha = if past { 0.85 } else { 0.35 };
        to.push(block(at, y - 1.6 * u, thin, 1.6 * u, WHITE, alpha));
    }
    let done = (long * part(p.time.0, p.time.1) / p.pixel).round() * p.pixel;
    to.push(block(x, y, done, 0.9 * u, hot, 1.0));
    let tip = (x + done, y - 0.4 * u);
    let r = 2.2 * u;
    to.push(shape(
        vec![
            tip,
            (tip.0 - r, tip.1 - r * 1.5),
            (tip.0 + r, tip.1 - r * 1.5),
        ],
        hot,
        1.0,
    ));
}

/// 正在唱的那句：後面一道淡淡的斜面，前面一個箭頭。放不下箭頭時不畫，字比較重要
fn target(to: &mut Vec<Mark>, p: &Panel, t: &Target, hot: [f32; 3]) {
    let (r, k) = (&t.rect, t.focus);
    let solid = p.solid.min(1.0);
    // 沒有底色時，箭頭要有深色的邊才看得清楚
    let mut arrow = |points: [(f32, f32); 3], middle: (f32, f32)| {
        if solid < 1.0 {
            let wide = points.map(|(x, y)| {
                (
                    middle.0 + (x - middle.0) * 1.5,
                    middle.1 + (y - middle.1) * 1.5,
                )
            });
            to.push(shape(wide.into(), BLACK, 0.5 * (1.0 - solid) * k));
        }
        to.push(shape(points.into(), hot, k));
    };
    if p.vertical {
        // 直式：在這一行的上面，往下指
        let size = (r.w * 0.2).clamp(5.0, 6.0 * p.grow);
        let (x, y) = (r.x + r.w / 2.0, r.y - size * 0.5);
        if y - size >= 2.0 {
            let top = y - size;
            arrow(
                [(x - size * 0.7, top), (x + size * 0.7, top), (x, y)],
                (x, y - size * 0.6),
            );
        }
        let (from, high) = (r.y, r.h);
        to.push(block(r.x, from, r.w, high, WHITE, 0.07 * solid * k));
        return;
    }
    let size = (r.h * 0.24).clamp(6.0, 8.0 * p.grow);
    let gap = size * 1.5;
    let (x, y) = (r.x - gap, r.y + r.h / 2.0);
    if x - size >= p.stage.x - 14.0 {
        let left = x - size;
        arrow(
            [(left, y - size * 0.7), (x, y), (left, y + size * 0.7)],
            (x - size * 0.6, y),
        );
    }
    let lean = r.h * 0.6;
    let left = (r.x - gap - size * 1.8).max(p.stage.x - lean);
    let right = (r.x + r.w + gap).min(p.stage.x + p.stage.w);
    to.push(slant(left, r.y, right - left, r.h, WHITE, 0.08 * solid * k));
}

/// 靈動島：字的兩邊各兩道斜線。rect 是正在唱的那句那一列
pub fn wings(rect: &Rect, color: [f32; 3], alpha: f32) -> Vec<Mark> {
    let high = (rect.h * 0.34).clamp(6.0, 9.0);
    let y = rect.y + (rect.h - high) / 2.0;
    let hot = accent(color);
    let right = rect.x + rect.w - 7.0 - high * 0.6;
    vec![
        slant(rect.x + 7.0, y, 2.6, high, hot, alpha),
        slant(rect.x + 11.0, y, 1.2, high, WHITE, 0.45 * alpha),
        slant(right - 5.2, y, 1.2, high, WHITE, 0.45 * alpha),
        slant(right - 2.6, y, 2.6, high, hot, alpha),
    ]
}
