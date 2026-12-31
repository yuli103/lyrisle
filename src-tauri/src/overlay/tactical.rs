//! 戰術介面：像終端機的儀表一樣，用細線、斜紋、編號和角框標出歌曲與正在唱的那句。
//! 圖形全部是自己用線條和色塊畫的。只算位置，單位是縮放前的 px；
//! 除了換歌和換句，只有時間往前走時才會變，暫停時不用重畫。

use super::geometry::LOW;
use crate::render::{
    painter::{Anchor, Mark, Rect, Sheet},
    tactical::{
        block, brackets, contours, hazard, shape, slant, style, triangle, wedge, word, BLACK,
        HAZARD, SIGNAL, WHITE,
    },
    text::Style,
    tween::Tween,
};

/// 換歌時線條伸展開來多久
const BOOT: f64 = 0.9;
/// 一句分成幾格
const CELLS: usize = 8;

/// 正在唱的那句在哪裡；換句時新舊兩句各有一個
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// 字的範圍
    pub rect: Rect,
    pub focus: f32,
}

/// 歌曲播到哪裡，三種樣子都要寫出來
pub struct State {
    pub color: [f32; 3],
    pub playing: bool,
    /// 播到第幾秒、全長幾秒
    pub time: (f64, f64),
    /// 第幾句、總共幾句
    pub line: (usize, usize),
    /// 每一句開始的時間，畫成時間軸上的刻度
    pub starts: Vec<f64>,
    /// 一個實際像素有多長，時間軸沒前進就不用重畫
    pub pixel: f32,
}

impl State {
    /// 目前這句走了幾格，總共 CELLS 格
    fn cells(&self) -> usize {
        let Some(i) = self.line.0.checked_sub(1) else {
            return 0;
        };
        let from = self.starts[i];
        let to = self.starts.get(i + 1).copied().unwrap_or(self.time.1);
        let done = part(self.time.0 - from, to - from);
        (done * CELLS as f32).ceil() as usize
    }

    pub(super) fn count(&self) -> String {
        format!("{:02} / {:02}", self.line.0, self.line.1)
    }
}

/// 畫面上的東西在哪裡
pub struct Panel<'a> {
    pub w: f32,
    pub h: f32,
    pub full: bool,
    pub vertical: bool,
    /// 小視窗的上緣放得下標籤、下緣放得下時間和第幾句
    pub headed: bool,
    pub footed: bool,
    /// 全螢幕時跟著螢幕變大
    pub grow: f32,
    /// 底色有多深；小視窗沒有底色時，只留下目前這句的標記
    pub solid: f32,
    /// 解鎖時的角框出現了多少，就不用再畫一次
    pub framed: f32,
    /// 內容的下緣，工具列一直都在的時候要讓開
    pub floor: f32,
    /// 歌詞的範圍
    pub stage: Rect,
    pub art: Option<Rect>,
    /// 封面下面和歌名之間有多少空間，沒有就是 0
    pub under: f32,
    pub targets: &'a [Target],
    pub state: &'a State,
    /// 底色的圓角，以及封面的圓角是邊長的幾倍
    pub radius: f32,
    pub round: f32,
    /// 工具列出現了多少
    pub covered: f32,
}

#[derive(Default)]
pub struct Tactical {
    song: String,
    /// 從歌名算出來的編號
    code: u32,
    boot: Tween,
    there: Tween,
    /// 換成戰術玻璃多少
    round: Tween,
}

fn hash(text: &str) -> u32 {
    text.bytes()
        .fold(0x811C_9DC5, |n, b| (n ^ b as u32).wrapping_mul(0x0100_0193))
}

/// 有顏色的歌詞就用它當強調色，畫面上才不會有兩種顏色
pub fn accent(ink: [f32; 3], base: [f32; 3]) -> [f32; 3] {
    let most = ink.iter().fold(0.0f32, |a, &b| a.max(b));
    let least = ink.iter().fold(1.0f32, |a, &b| a.min(b));
    // 慢慢換過去，換歌時顏色才不會跳
    let k = ((most - least) / 0.12).clamp(0.0, 1.0);
    std::array::from_fn(|i| base[i] + (ink[i] - base[i]) * k)
}

pub(super) fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// 量字的寬和高
pub(super) type Measure<'a> = &'a dyn Fn(&str, &Style) -> (f32, f32);

impl Tactical {
    /// 每張畫面先呼叫一次
    pub fn step(&mut self, on: bool, soft: bool, song: &str, now: f64) {
        // 從簡潔換過來時直接是新的樣子，不用先經過另一種
        match self.there.get(now) > 0.0 {
            true if on => self.round.go(soft as u8 as f32, now, 0.4),
            true => {}
            false => self.round = Tween::at(soft as u8 as f32),
        }
        self.there.go(on as u8 as f32, now, 0.4);
        if song != self.song {
            self.song = song.into();
            self.code = hash(song);
            self.boot = Tween::default();
            self.boot.go(1.0, now, BOOT);
        }
    }

    pub fn moving(&self, now: f64) -> bool {
        self.there.moving(now)
            || self.round.moving(now)
            || self.there.get(now) > 0.0 && self.boot.moving(now)
    }

    pub fn there(&self, now: f64) -> f32 {
        self.there.get(now)
    }

    /// 直角和斜切的程度
    pub fn sharp(&self, now: f64) -> f32 {
        self.there.get(now) * (1.0 - self.round.get(now))
    }

    /// 戰術玻璃的程度
    pub fn soft(&self, now: f64) -> f32 {
        self.there.get(now) * self.round.get(now)
    }

    /// 像器材編號的歌曲代號
    pub(super) fn label(&self) -> String {
        format!("{:02X}-{:04}", self.code >> 24, self.code % 10_000)
    }

    pub fn sheet(&self, p: &Panel, opacity: f32, now: f64, measure: Measure) -> Vec<Sheet> {
        let boot = match self.song.is_empty() {
            true => 1.0,
            false => self.boot.get(now),
        };
        let clip = Rect::new(0.0, 0.0, p.w, p.h);
        let (sharp, soft) = (self.sharp(now) * opacity, self.soft(now) * opacity);
        let mut all = Vec::new();
        if sharp > 0.0 {
            all.extend(finish(self.sharp_sheet(p, boot, measure), clip, sharp));
        }
        if soft > 0.0 {
            all.extend(finish(self.soft_sheet(p, boot, measure), clip, soft));
        }
        all
    }

    fn sharp_sheet(&self, p: &Panel, boot: f32, measure: Measure) -> Vec<Sheet> {
        let hot = accent(p.state.color, SIGNAL);
        let mut sheets = self.edges(p, boot, hot, measure);
        // 封面的角框和目前這句的標記，換樣子時要跟著封面和字走
        let mut cover = Vec::new();
        if let Some(art) = &p.art {
            self.cover(&mut cover, p, art, boot, hot);
        }
        let mut line = Vec::new();
        for t in p.targets.iter().filter(|t| t.focus > 0.0) {
            target(&mut line, p, t, hot);
        }
        sheets.extend([
            sheet(cover, Anchor::Art, Rect::default()),
            sheet(line, Anchor::Line, Rect::default()),
        ]);
        sheets
    }

    /// 視窗和全螢幕用同一套：格點、倒三角、上面的標籤、下面的時間軸。
    /// 視窗越小，留下的越少；最小的時候只剩時間軸
    fn edges(&self, p: &Panel, grown: f32, hot: [f32; 3], measure: Measure) -> Vec<Sheet> {
        // 小視窗沒有底色時，線條會浮在桌面上
        let seen = if p.full { 1.0 } else { p.solid.min(1.0) };
        let boot = grown * seen;
        if boot <= 0.0 {
            return Vec::new();
        }
        let (mut back, mut head, mut time, mut foot) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let to = &mut back;
        let (w, h, state) = (p.w, p.floor, p.state);
        let u = if p.full { p.grow } else { 1.7 };
        // 線條和刻度比標籤細，才不會搶走歌詞
        let fine = if p.full { p.grow } else { 1.25 };
        let side = match (p.full, p.vertical) {
            (true, _) => w * 0.05,
            (_, true) => 18.0,
            _ => 24.0,
        };
        let right = w - side;
        // 視窗的工具列上緣就是時間軸
        let base = if p.full { h - 11.0 } else { h - 4.0 };
        if p.full || p.h >= 110.0 {
            let cut = h * 0.42;
            to.push(shape(
                vec![(w * 0.74 + cut, 0.0), (w, 0.0), (w, h), (w * 0.74, h)],
                WHITE,
                if p.full { 0.022 } else { 0.03 } * seen,
            ));
        }
        if p.full || p.headed {
            self.field(to, p, fine, boot);
        }

        // 右下角的大編號；直式的歌詞從右邊排，改放左邊
        let footed = p.full || p.footed;
        let low = if footed { 9.0 * u } else { 4.0 * u };
        if state.line.1 > 0 && (p.full || p.headed) {
            let big = match p.full {
                true => w.min(h) * 0.3,
                false => (h * 0.5).min(w * 0.34),
            };
            let number = format!("{:02}", state.line.0);
            let (nw, nh) = measure(&number, &style(big));
            let x = match (p.vertical, p.full) {
                (true, true) => p.stage.x,
                (true, false) => side,
                _ => right - nw,
            };
            to.push(word(number, big, (x, base - low - nh), WHITE, 0.065 * boot));
        }

        let small = 6.4 * u;
        if footed {
            let to = &mut foot;
            if state.line.1 > 0 {
                // 第幾句寫在白色的牌子上，像零件的編號
                let whole = format!("/ {:02}", state.line.1);
                let (ww, lh) = measure(&whole, &style(small));
                let number = format!("{:02}", state.line.0);
                let (nw, _) = measure(&number, &style(small));
                let y = base - 7.2 * u - lh;
                to.push(word(whole, small, (right - ww, y), WHITE, 0.7 * boot));
                let plate = Rect::new(
                    right - ww - nw - 8.0 * u,
                    y - 0.6 * u,
                    nw + 5.0 * u,
                    lh + 1.2 * u,
                );
                // 半透明的視窗裡牌子也要夠亮，黑字才讀得到
                let clear = (boot * 1.3).min(1.0);
                to.push(block(
                    plate.x,
                    plate.y,
                    plate.w,
                    plate.h,
                    WHITE,
                    0.95 * clear,
                ));
                to.push(word(number, small, (plate.x + 2.5 * u, y), BLACK, clear));
                let (lw, _) = measure("LINE", &style(small));
                let x = plate.x - 3.0 * u - lw;
                to.push(word("LINE".into(), small, (x, y), WHITE, 0.7 * boot));
                let lw = right - x;
                let high = 4.0 * u;
                let at = (right - lw - 5.0 * u, y + (lh - high) / 2.0);
                cells(to, at, high, state.cells(), hot, boot);
            }
            let time = format!("{} / {}", clock(state.time.0), clock(state.time.1));
            let (tw, lh) = measure(&time, &style(small));
            let y = base - 7.2 * u - lh;
            to.push(word(time, small, (side, y), WHITE, 0.7 * boot));
            if p.full {
                let at = (side + tw + 10.0 * u, y);
                to.push(word(
                    "LYRISLE TERMINAL".into(),
                    small,
                    at,
                    WHITE,
                    0.3 * boot,
                ));
            }
        }
        if p.full || p.headed {
            let top = if p.full { p.h * 0.03 } else { 5.0 };
            // 下面沒有地方寫第幾句時，寫在上面
            let count = !footed && state.line.1 > 0;
            let at = (side, right, top);
            self.header(&mut head, at, state, count, (u, grown, seen), hot, measure);
        }
        if p.full || p.h >= LOW {
            timeline(
                &mut time,
                state,
                (side, base, right - side),
                (fine, boot),
                hot,
            );
        }
        // 高度都照 u，換樣子時才知道要放大多少
        let top = if p.full { p.h * 0.03 } else { 5.0 };
        let span = |y: f32, u: f32| Rect::new(side, y, right - side, 10.5 * u);
        vec![
            sheet(back, Anchor::Frame, Rect::default()),
            sheet(head, Anchor::Head, span(top, u)),
            sheet(time, Anchor::Time, span(base - 10.5 * fine, fine)),
            sheet(foot, Anchor::Foot, span(base - 15.2 * u, u)),
        ]
    }

    /// 底圖：十字格點、倒三角、右緣的刻度和四個角
    fn field(&self, to: &mut Vec<Mark>, p: &Panel, u: f32, boot: f32) {
        let (w, h) = (p.w, p.floor);
        // 放在右上角，邊線才不會穿過歌詞
        let (cx, cy, size) = (w * 0.885, h * 0.2, w.min(h) * 0.27);
        // 小視窗裡會和歌詞、大編號擠在一起
        if p.full || w >= 700.0 && h >= 330.0 {
            // 每首歌的地形不一樣
            let at = (w * 0.8, h * 0.9);
            let thick = (0.45 * u).max(1.0);
            contours(to, at, w.min(h) * 0.5, thick, self.code, 0.07 * boot);
            for (k, alpha) in [(1.0, 0.09), (0.72, 0.05)] {
                let size = size * k * (0.9 + 0.1 * boot);
                let thick = (0.6 * u).max(1.0);
                triangle(to, (cx, cy + 8.0), size, thick, alpha * boot);
            }
        }
        let step = w.max(h) / 12.0;
        let arm = 1.6 * u;
        let thin = (0.45 * u).max(1.0);
        for i in 0..=(w / step) as usize {
            for j in 0..=(h / step) as usize {
                let (x, y) = ((i as f32 + 0.5) * step, (j as f32 + 0.5) * step);
                // 封面上不畫
                if y > h || p.art.is_some_and(|a| a.zoom(1.05).contains(x, y)) {
                    continue;
                }
                let alpha = 0.13 * boot;
                to.push(block(
                    x - arm,
                    y - thin / 2.0,
                    arm * 2.0,
                    thin,
                    WHITE,
                    alpha,
                ));
                to.push(block(
                    x - thin / 2.0,
                    y - arm,
                    thin,
                    arm * 2.0,
                    WHITE,
                    alpha,
                ));
            }
        }
        // 右緣中間的刻度，每五格長一點
        let edge = if p.full { w * 0.018 } else { 5.0 };
        let (from, long) = (h * 0.32, h * 0.36);
        let count = (long / (5.6 * u)) as usize;
        for i in 0..=count {
            let y = from + long * i as f32 / count.max(1) as f32;
            let wide = if i % 5 == 0 { 4.8 * u } else { 2.4 * u };
            to.push(block(w - edge - wide, y, wide, thin, WHITE, 0.3 * boot));
        }
        // 解鎖的小視窗已經有角框
        let rim = if p.full { p.h * 0.014 } else { 4.0 };
        let long = if p.full { 14.0 * u } else { 14.0 };
        let alpha = 0.55 * boot * (1.0 - p.framed.clamp(0.0, 1.0));
        if alpha > 0.0 {
            let whole = Rect::new(0.0, 0.0, w, p.h);
            let thick = (0.7 * u).max(1.0);
            brackets(to, &whole, -rim, long, thick, alpha);
            let inside = rim + 3.0 * u;
            wedge(to, (w - inside, p.h - inside), 6.0 * u, alpha / 0.55 * 0.95);
        }
    }

    /// 上面一排：狀態標籤、細線、斜紋、代號。放不下的時候從中間開始省
    #[allow(clippy::too_many_arguments)]
    fn header(
        &self,
        to: &mut Vec<Mark>,
        (left, right, top): (f32, f32, f32),
        state: &State,
        count: bool,
        (u, grown, seen): (f32, f32, f32),
        hot: [f32; 3],
        measure: Measure,
    ) {
        let boot = grown * seen;
        let small = 6.4 * u;
        let tall = 10.5 * u;
        let label = if state.playing {
            "NOW PLAYING"
        } else {
            "STANDBY"
        };
        let (tw, th) = measure(label, &style(small));
        let tag = tw + 9.0 * u;
        let lit = if state.playing { hot } else { WHITE };
        to.push(slant(left, top, tag * grown, tall, lit, 0.95 * boot));
        let at = (
            left + tall * 0.3 + (tag - tw) / 2.0,
            top + (tall - th) / 2.0,
        );
        to.push(word(label.into(), small, at, BLACK, boot));
        // 標籤後面再兩道，和靈動島的一樣
        let from = left + tag + 2.4 * u;
        slashes(to, (from, top), tall, u, boot, lit);
        let from = from + 9.0 * u + tall * 0.6;

        let mut end = right;
        if count {
            let count = state.count();
            let (lw, lh) = measure(&count, &style(small));
            if end - lw > from {
                let at = (end - lw, top + (tall - lh) / 2.0);
                to.push(word(count, small, at, WHITE, 0.7 * boot));
                end -= lw + 5.0 * u;
            }
            let high = 4.0 * u;
            if end - 36.0 * u > from {
                let at = (end, top + (tall - high) / 2.0);
                cells(to, at, high, state.cells(), hot, boot);
                end -= 42.0 * u;
            }
        }
        let code = format!("TRACK {}", self.label());
        let (cw, ch) = measure(&code, &style(small));
        if end - cw > from {
            let at = (end - cw, top + (tall - ch) / 2.0);
            to.push(word(code, small, at, WHITE, 0.7 * boot));
            end -= cw + 6.0 * u;
        }
        if end - 40.0 * u > from + 12.0 * u {
            let high = tall * 0.5;
            let band = Rect::new(end - 40.0 * u, top + (tall - high) / 2.0, 40.0 * u, high);
            hazard(to, band, 0.9 * boot);
            end = band.x - 6.0 * u;
            let long = (end - from).max(0.0) * grown;
            let thin = (0.45 * u).max(1.0);
            to.push(block(
                from,
                top + tall / 2.0,
                long,
                thin,
                WHITE,
                0.22 * boot,
            ));
        }
    }

    /// 靈動島上的線條，照現在是哪一種樣子
    pub fn strip(&self, s: &Strip, now: f64, measure: Measure) -> Vec<Sheet> {
        let mut all = self.sharp_strip(s, now, measure);
        let soft = self.soft(now);
        if soft > 0.0 {
            all.extend(finish(self.soft_strip(s, measure), s.frame, soft));
        }
        all
    }

    /// 靈動島：和視窗同一套，縮到只剩目前這句的箭頭、斜線和時間軸；展開時上面多一排標籤
    fn sharp_strip(&self, s: &Strip, now: f64, measure: Measure) -> Vec<Sheet> {
        /// 標籤的大小
        const U: f32 = 1.7;
        let there = self.sharp(now);
        if there <= 0.0 {
            return Vec::new();
        }
        let hot = accent(s.state.color, SIGNAL);
        let f = &s.frame;
        let seen = there * s.solid.min(1.0);
        let (mut edges, mut head, mut time) = (Vec::new(), Vec::new(), Vec::new());
        if seen > 0.0 {
            let long = 7.0;
            let thick = 1.0;
            let (right, bottom) = (f.x + f.w, f.y + f.h);
            // 沒有斜切的角畫直角，斜切的兩角各一道斜線
            let corner = |to: &mut Vec<Mark>, x: f32, y: f32, dx: f32, dy: f32| {
                let at = |v: f32, d: f32, size: f32| if d > 0.0 { v } else { v - size };
                to.push(block(
                    at(x, dx, long),
                    at(y, dy, thick),
                    long,
                    thick,
                    WHITE,
                    0.6 * seen,
                ));
                let y = y + thick * dy;
                let high = long - thick;
                to.push(block(
                    at(x, dx, thick),
                    at(y, dy, high),
                    thick,
                    high,
                    WHITE,
                    0.6 * seen,
                ));
            };
            corner(&mut edges, right - 3.0, f.y + 3.0, -1.0, 1.0);
            corner(&mut edges, f.x + 3.0, bottom - 3.0, 1.0, -1.0);
            if s.cut > 0.0 {
                let (c, t) = (s.cut, 2.0);
                for (x, y, d, color) in [(f.x, f.y, 1.0, hot), (right, bottom, -1.0, HAZARD)] {
                    let points = vec![
                        (x, y + c * d),
                        (x + c * d, y),
                        (x + (c + t) * d, y),
                        (x, y + (c + t) * d),
                    ];
                    edges.push(shape(points, color, 0.9 * seen));
                }
            } else {
                corner(&mut edges, f.x + 3.0, f.y + 3.0, 1.0, 1.0);
                corner(&mut edges, right - 3.0, bottom - 3.0, -1.0, -1.0);
            }
            if s.open > 0.0 {
                let shown = seen * s.open;
                let at = (f.x + 14.0, right - 14.0, f.y + 6.0);
                self.header(&mut head, at, s.state, true, (U, 1.0, shown), hot, measure);
            }
            let at = (f.x + 14.0, bottom - 5.0, f.w - 28.0);
            timeline(&mut time, s.state, at, (1.0, seen), hot);
        }
        // 字的左邊一個箭頭，右邊兩道斜線
        let mut line = Vec::new();
        let r = &s.line;
        let size = (r.h * 0.17).clamp(6.0, 8.0);
        let y = r.y + r.h / 2.0;
        let x = r.x + 8.0;
        let points = [(x, y - size * 0.7), (x + size, y), (x, y + size * 0.7)];
        arrow(&mut line, points, s.solid.min(1.0), there, hot);
        // 視窗在這裡有斜面，島太小不畫；留個位置，換樣子時才接得起來
        line.push(slant(r.x, r.y + 9.0, r.w, r.h - 18.0, WHITE, 0.0));
        let high = size * 1.2;
        let x = r.x + r.w - 9.0 - 5.2 - high * 0.6;
        slashes(&mut line, (x, y - high / 2.0), high, 1.0, there, hot);
        let span = |y: f32, h: f32| Rect::new(f.x + 14.0, y, f.w - 28.0, h);
        let base = f.y + f.h - 5.0;
        let sheets = vec![
            sheet(edges, Anchor::Frame, Rect::default()),
            sheet(head, Anchor::Head, span(f.y + 6.0, 10.5 * U)),
            sheet(time, Anchor::Time, span(base - 10.5, 10.5)),
            sheet(line, Anchor::Line, Rect::default()),
        ];
        finish(sheets, *f, 1.0)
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

pub(super) fn part(at: f64, whole: f64) -> f32 {
    if whole > 0.0 {
        (at / whole).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

pub(super) fn sheet(marks: Vec<Mark>, on: Anchor, span: Rect) -> Sheet {
    Sheet {
        marks,
        on,
        span,
        ..Default::default()
    }
}

/// 空的不留
fn finish(mut sheets: Vec<Sheet>, clip: Rect, opacity: f32) -> Vec<Sheet> {
    sheets.retain(|s| !s.marks.is_empty());
    for s in &mut sheets {
        (s.clip, s.opacity) = (clip, opacity);
    }
    sheets
}

/// 時間軸：每一句是一個刻度，太擠的時候不畫刻度
fn timeline(
    to: &mut Vec<Mark>,
    state: &State,
    (x, y, long): (f32, f32, f32),
    (u, alpha): (f32, f32),
    hot: [f32; 3],
) {
    let (now, whole) = state.time;
    let thin = (0.45 * u).max(1.0);
    to.push(block(x, y, long, thin, WHITE, 0.3 * alpha));
    if whole <= 0.0 {
        return;
    }
    if long >= state.starts.len() as f32 * 4.0 * u {
        for start in &state.starts {
            let at = x + long * part(*start, whole);
            let bright = if *start <= now { 0.85 } else { 0.35 };
            let high = (1.6 * u).max(2.0);
            to.push(block(at, y - high, thin, high, WHITE, bright * alpha));
        }
    }
    let done = (long * part(now, whole) / state.pixel).round() * state.pixel;
    to.push(block(x, y, done, (0.9 * u).max(1.5), hot, alpha));
    let tip = (x + done, y - 0.4 * u);
    let r = 2.2 * u;
    to.push(shape(
        vec![
            tip,
            (tip.0 - r, tip.1 - r * 1.5),
            (tip.0 + r, tip.1 - r * 1.5),
        ],
        hot,
        alpha,
    ));
}

/// 目前這句走到第幾格，靠右排；at 是右邊和上緣
fn cells(
    to: &mut Vec<Mark>,
    (right, y): (f32, f32),
    high: f32,
    done: usize,
    hot: [f32; 3],
    alpha: f32,
) {
    let step = high;
    let from = right - step * CELLS as f32 - high * 0.6;
    for i in 0..CELLS {
        let (color, bright) = if i < done { (hot, 0.95) } else { (WHITE, 0.22) };
        let x = from + step * i as f32;
        to.push(slant(x, y, step * 0.62, high, color, bright * alpha));
    }
}

/// 一粗一細的兩道斜線，三種樣子都有
fn slashes(to: &mut Vec<Mark>, (x, y): (f32, f32), high: f32, u: f32, alpha: f32, hot: [f32; 3]) {
    to.push(slant(x, y, 2.6 * u, high, hot, alpha));
    to.push(slant(x + 4.0 * u, y, 1.2 * u, high, WHITE, 0.45 * alpha));
}

/// 指著目前這句的箭頭。沒有底色時要有深色的邊才看得清楚
fn arrow(to: &mut Vec<Mark>, points: [(f32, f32); 3], solid: f32, k: f32, hot: [f32; 3]) {
    // 底色夠深時看不見，但仍然放著：換樣子時兩邊的標記數量要一樣才接得起來
    let middle = points
        .iter()
        .fold((0.0, 0.0), |m, p| (m.0 + p.0 / 3.0, m.1 + p.1 / 3.0));
    let wide = points.map(|(x, y)| {
        (
            middle.0 + (x - middle.0) * 1.5,
            middle.1 + (y - middle.1) * 1.5,
        )
    });
    to.push(shape(wide.into(), BLACK, 0.5 * (1.0 - solid) * k));
    to.push(shape(points.into(), hot, k));
}

/// 正在唱的那句：後面一道淡淡的斜面，前面一個箭頭，最後兩道斜線。放不下就不畫，字比較重要
fn target(to: &mut Vec<Mark>, p: &Panel, t: &Target, hot: [f32; 3]) {
    let (r, k) = (&t.rect, t.focus);
    let solid = p.solid.min(1.0);
    if p.vertical {
        // 直式：在這一行的上面，往下指
        let size = (r.w * 0.2).clamp(5.0, 6.0 * p.grow);
        let (x, y) = (r.x + r.w / 2.0, r.y - size * 0.5);
        if y - size >= 2.0 {
            let top = y - size;
            let points = [(x - size * 0.7, top), (x + size * 0.7, top), (x, y)];
            arrow(to, points, solid, k, hot);
        }
        to.push(block(r.x, r.y, r.w, r.h, WHITE, 0.07 * solid * k));
        return;
    }
    let size = (r.h * 0.24).clamp(6.0, 8.0 * p.grow);
    let gap = size * 1.5;
    let (x, y) = (r.x - gap, r.y + r.h / 2.0);
    // 放不下的也照樣放著，只是看不見：換樣子時兩邊的標記數量一樣才接得起來
    let fits = |yes: bool| if yes { k } else { 0.0 };
    let tip = x - size;
    let points = [(tip, y - size * 0.7), (x, y), (tip, y + size * 0.7)];
    arrow(to, points, solid, fits(tip >= p.stage.x - 14.0), hot);
    let lean = r.h * 0.6;
    let left = (r.x - gap - size * 1.8).max(p.stage.x - lean);
    let right = (r.x + r.w + gap).min(p.stage.x + p.stage.w);
    to.push(slant(left, r.y, right - left, r.h, WHITE, 0.08 * solid * k));
    let u = if p.full { p.grow } else { 1.25 };
    let after = right + 2.4 * u;
    let shown = fits(after + 5.2 * u + lean <= p.stage.x + p.stage.w + 14.0);
    slashes(to, (after, r.y), r.h, u, 0.85 * solid * shown, hot);
}

/// 靈動島上的東西在哪裡
pub struct Strip<'a> {
    pub frame: Rect,
    /// 左上角和右下角斜切多少
    pub cut: f32,
    /// 正在唱的那句那一列
    pub line: Rect,
    pub solid: f32,
    /// 展開了多少
    pub open: f32,
    pub state: &'a State,
    /// 以下只有戰術玻璃用到：圓角、文字和音量條的左緣、按鈕的上緣
    pub radius: f32,
    pub rim: Rect,
    pub text: f32,
    pub bars: f32,
    pub foot: f32,
}
