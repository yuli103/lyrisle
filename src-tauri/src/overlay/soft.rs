//! 戰術玻璃：和戰術介面標出同樣的東西，換成圓角、膠囊和留白，只有一個黃色重點。
//! 只算位置，單位是縮放前的 px。

use super::{
    geometry::LOW,
    tactical::{accent, clock, part, sheet, Measure, Panel, State, Strip, Tactical},
};
use crate::render::{
    painter::{Anchor, Mark, Rect, Sheet},
    tactical::{arcs, pill, style, word, BLACK, GOLD, WHITE},
};

/// 靈動島展開時，時間軸占多高
pub const FOOT: f32 = 19.0;
/// 靈動島右邊的音量條占多寬
pub const BARS: f32 = 21.0;

impl Tactical {
    /// 視窗和全螢幕：外框、上面的標籤、下面的時間軸、封面的角框和目前這句的記號
    pub(super) fn soft_sheet(&self, p: &Panel, grown: f32, measure: Measure) -> Vec<Sheet> {
        let hot = accent(p.state.color, GOLD);
        // 小視窗沒有底色時，只留下目前這句的記號
        let seen = if p.full {
            1.0
        } else {
            (p.solid / 0.6).min(1.0)
        };
        let mut frame = Vec::new();
        if !p.full && seen > 0.0 {
            frame.push(rim(&Rect::new(0.0, 0.0, p.w, p.h), p.radius, 0.17 * seen));
        }
        let u = if p.full { p.grow } else { 1.7 };
        let side = match (p.full, p.vertical) {
            (true, _) => p.w * 0.05,
            (_, true) => 18.0,
            _ => 26.0,
        };
        let right = p.w - side;
        let mut head = Vec::new();
        let tall = 12.0 * u;
        let top = if p.full { p.h * 0.034 } else { 9.0 };
        let boot = grown * seen;
        if p.full || p.headed {
            let count = p.full || !p.footed;
            let at = (side, right, top, tall);
            self.tags(&mut head, at, p, count, (u, boot), hot, measure);
        }
        let mut foot = Vec::new();
        let mut time = Vec::new();
        let state = p.state;
        // 全螢幕的時間軸在一條玻璃膠囊裡，工具列出現時讓位
        let shown = boot * if p.full { 1.0 - p.covered } else { 1.0 };
        let long = right - side;
        let deep = 17.0 * u;
        let middle = match (p.full, p.footed, p.floor < p.h) {
            (true, ..) => p.h - p.h * 0.024 - deep / 2.0,
            (_, true, true) => p.floor - 8.0,
            (_, true, false) => p.floor - 12.0,
            (.., true) => p.floor - 4.0,
            _ => p.floor - 8.0,
        };
        if p.full || p.h >= LOW {
            let (mut from, mut to) = (side, right);
            if p.full {
                let dock = Rect::new(side, middle - deep / 2.0, long, deep);
                foot.push(pill(dock, deep / 2.0, WHITE, 0.10 * shown));
                foot.push(rim(&dock, deep / 2.0, 0.17 * shown));
                (from, to) = (side + 9.0 * u, right - 9.0 * u);
            }
            if p.full || p.footed {
                let small = 6.4 * u;
                let mut write = |words: String, x: f32, end: bool, alpha: f32| {
                    let (w, h) = measure(&words, &style(small));
                    let x = if end { x - w } else { x };
                    let at = (x, middle - h / 2.0);
                    foot.push(word(words, small, at, WHITE, alpha * shown));
                    w + 7.0 * u
                };
                // 全螢幕的句數寫在上面，這裡寫總長
                let last = match p.full {
                    true => clock(state.time.1),
                    false => state.count(),
                };
                from += write(clock(state.time.0), from, false, 0.95);
                to -= write(last, to, true, 0.7);
            }
            let high = if p.full { 2.6 * u } else { 3.0 };
            let at = Rect::new(from, middle - high / 2.0, to - from, high);
            track(&mut time, state, at, shown, hot);
        }
        let mut art = Vec::new();
        if let Some(r) = p.art.filter(|r| r.w >= 40.0) {
            let out = (if p.full { 4.5 * u } else { 4.0 }) + (1.0 - grown) * r.w * 0.04;
            let whole = Rect::new(r.x - out, r.y - out, r.w + out * 2.0, r.h + out * 2.0);
            let round = r.w * p.round + out;
            let thick = if p.full { 0.8 * u } else { 1.5 };
            arcs(&mut art, &whole, round, r.w * 0.05, thick, 0.8 * grown);
        }
        let (mut line, mut number) = (Vec::new(), Vec::new());
        for t in p.targets.iter().filter(|t| t.focus > 0.0) {
            let (r, k) = (&t.rect, t.focus);
            // 沒有底色時要有深色的邊才看得清楚
            let bar = match (p.vertical, p.full) {
                (true, _) => {
                    let high = 1.4 * p.grow + 1.6;
                    let wide = r.w * 0.4;
                    Rect::new(r.x + (r.w - wide) / 2.0, r.y - high * 2.0 - 2.0, wide, high)
                }
                (_, true) => {
                    let small = 6.4 * u;
                    let words = format!("{:02}", state.line.0);
                    let high = measure(&words, &style(small)).1;
                    let y = r.y - high * 0.9;
                    let at = (r.x + 13.0 * u, y - high / 2.0);
                    number.push(word(words, small, at, WHITE, 0.9 * k));
                    Rect::new(r.x, y - 1.1 * u, 9.0 * u, 2.2 * u)
                }
                _ => Rect::new(r.x - 9.0, r.y + r.h * 0.14, 3.0, r.h * 0.72),
            };
            let edge = Rect::new(bar.x - 1.0, bar.y - 1.0, bar.w + 2.0, bar.h + 2.0);
            let bare = 0.5 * (1.0 - seen);
            line.push(pill(edge, edge.w.min(edge.h) / 2.0, BLACK, bare * k));
            line.push(pill(bar, bar.w.min(bar.h) / 2.0, hot, k));
        }
        let span = |y: f32, h: f32| Rect::new(side, y, long, h);
        vec![
            sheet(frame, Anchor::Frame, Rect::default()),
            sheet(head, Anchor::Head, span(top, 10.5 * u)),
            sheet(foot, Anchor::Foot, span(middle - 5.25 * u, 10.5 * u)),
            sheet(time, Anchor::Time, span(middle - 5.25 * u, 10.5 * u)),
            sheet(art, Anchor::Art, Rect::default()),
            sheet(line, Anchor::Line, Rect::default()),
            sheet(number, Anchor::Line, Rect::default()),
        ]
    }

    /// 上面一排：黃色的狀態膠囊、歌曲代號，右邊是第幾句。放不下的就不寫
    #[allow(clippy::too_many_arguments)]
    fn tags(
        &self,
        to: &mut Vec<Mark>,
        (left, right, top, tall): (f32, f32, f32, f32),
        p: &Panel,
        count: bool,
        (u, alpha): (f32, f32),
        hot: [f32; 3],
        measure: Measure,
    ) {
        let small = 6.4 * u;
        let size = |words: &str| measure(words, &style(small));
        let label = status(p.state);
        let code = format!("TRACK {}", self.label());
        let (lw, lh) = size(label);
        let (cw, _) = size(&code);
        let tag = Rect::new(left, top, lw + tall * 0.9, tall);
        let y = top + (tall - lh) / 2.0;
        let after = tag.x + tag.w + 6.0 * u;
        let fits = after + cw <= right;
        if p.full && fits {
            // 兩個標籤一起放在玻璃膠囊裡
            let pad = 3.0 * u;
            let whole = Rect::new(
                left - pad,
                top - pad,
                after + cw + 7.0 * u - left + pad,
                tall + pad * 2.0,
            );
            to.push(pill(whole, whole.h / 2.0, WHITE, 0.10 * alpha));
            to.push(rim(&whole, whole.h / 2.0, 0.17 * alpha));
        }
        let lit = if p.state.playing { hot } else { WHITE };
        to.push(pill(tag, tall / 2.0, lit, alpha));
        let at = (tag.x + (tag.w - lw) / 2.0, y);
        to.push(word(label.into(), small, at, BLACK, alpha));
        if fits {
            let bright = if p.full { 0.95 } else { 0.65 };
            to.push(word(code, small, (after, y), WHITE, bright * alpha));
        }
        if count && p.state.line.1 > 0 {
            let words = format!("LINE {}", p.state.count());
            let (w, _) = size(&words);
            let used = if fits { after + cw } else { tag.x + tag.w };
            if right - w > used + 8.0 * u {
                to.push(word(words, small, (right - w, y), WHITE, 0.65 * alpha));
            }
        }
    }

    /// 靈動島：平常只有右邊的音量條；展開時多一排標籤，和下面的時間軸
    pub(super) fn soft_strip(&self, s: &Strip, measure: Measure) -> Vec<Sheet> {
        let hot = accent(s.state.color, GOLD);
        let (f, seen) = (&s.frame, (s.solid / 0.5).min(1.0));
        let frame = vec![rim(&s.rim, s.radius, 0.17 * seen)];
        let (mut head, mut foot, mut time) = (Vec::new(), Vec::new(), Vec::new());
        let small = 11.0;
        let open = seen * s.open;
        let (left, right) = (f.x + 20.0, f.x + f.w - 20.0);
        let middle = s.foot - FOOT / 2.0;
        let top = f.y + 10.0;
        if open > 0.0 {
            let (_, h) = measure("0", &style(small));
            let y = top + (10.5 - h) / 2.0;
            let mut x = s.text;
            let bar = Rect::new(x, top + 3.9, 12.0, 2.8);
            head.push(pill(bar, 1.3, hot, open));
            x += 17.0;
            let code = format!("TRACK {}", self.label());
            let wide = measure(&code, &style(small)).0;
            head.push(word(code, small, (x, y), WHITE, 0.95 * open));
            if s.state.line.1 > 0 {
                let at = (x + wide + 8.0, y);
                let words = format!("LINE {}", s.state.count());
                head.push(word(words, small, at, WHITE, 0.6 * open));
            }
            let y = middle - h / 2.0;
            let (from, last) = (clock(s.state.time.0), clock(s.state.time.1));
            let (a, b) = (
                measure(&from, &style(small)).0,
                measure(&last, &style(small)).0,
            );
            foot.push(word(from, small, (left, y), WHITE, 0.95 * open));
            foot.push(word(last, small, (right - b, y), WHITE, 0.6 * open));
            let from = left + a + 9.0;
            let long = right - b - 9.0 - from;
            let at = Rect::new(from, middle - 1.5, long, 3.0);
            track(&mut time, s.state, at, open, hot);
        }
        let mut line = Vec::new();
        let y = s.line.y + s.line.h / 2.0;
        for (i, tall) in levels(s.state).into_iter().enumerate() {
            let x = s.bars + i as f32 * 4.5;
            let bare = Rect::new(x - 1.0, y - tall / 2.0 - 1.0, 5.0, tall + 2.0);
            line.push(pill(bare, 2.5, BLACK, 0.5 * (1.0 - seen)));
            line.push(pill(Rect::new(x, y - tall / 2.0, 3.0, tall), 1.5, hot, 1.0));
        }
        let span = |y: f32| Rect::new(left, y, right - left, 10.5);
        vec![
            sheet(frame, Anchor::Frame, Rect::default()),
            sheet(head, Anchor::Head, span(top)),
            sheet(foot, Anchor::Foot, span(middle - 5.25)),
            sheet(time, Anchor::Time, span(middle - 5.25)),
            sheet(line, Anchor::Line, Rect::default()),
        ]
    }
}

fn status(state: &State) -> &'static str {
    match state.playing {
        true => "NOW PLAYING",
        false => "STANDBY",
    }
}

/// 玻璃邊緣的細亮線
fn rim(r: &Rect, radius: f32, alpha: f32) -> Mark {
    Mark::Fill {
        rect: Rect::new(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0),
        radius: (radius - 0.5).max(0.0),
        color: WHITE,
        alpha,
        line: 1.0,
    }
}

/// 五條高低不同的音量條，跟著歌曲的時間起伏；不是真的音量。暫停時就停住
fn levels(state: &State) -> [f32; 5] {
    let t = state.time.0;
    let wave = |i: usize| {
        let (fast, slow) = (5.1 + i as f64 * 0.83, 2.3 + i as f64 * 0.37);
        let k = (t * fast + i as f64 * 1.9).sin() * 0.6 + (t * slow + i as f64).sin() * 0.4;
        4.0 + (k as f32 * 0.5 + 0.5) * 9.0
    };
    // 以四分之一像素為單位，變化太小就不用重畫
    std::array::from_fn(|i| (wave(i) * 4.0).round() / 4.0)
}

/// 時間軸：一句一段圓角的線，唱過的亮、正在唱的是黃色。太擠時只畫一整條
fn track(to: &mut Vec<Mark>, state: &State, r: Rect, alpha: f32, hot: [f32; 3]) {
    let (now, whole) = state.time;
    if r.w <= 0.0 {
        return;
    }
    let round = r.h / 2.0;
    let gap = r.h * 1.2;
    let cuts = match r.w >= state.starts.len() as f32 * r.h * 4.0 {
        true => state.starts.as_slice(),
        false => &[],
    };
    let x = |t: f64| r.x + r.w * part(t, whole);
    let edges = std::iter::once(0.0).chain(cuts.iter().copied());
    let ends = cuts.iter().copied().chain([whole]);
    let at = r.x + ((x(now) - r.x) / state.pixel).round() * state.pixel;
    let mut first = true;
    for (from, end) in edges.zip(ends) {
        let last = end >= whole;
        let a = x(from) + if first { 0.0 } else { gap / 2.0 };
        let b = if last { r.x + r.w } else { x(end) - gap / 2.0 };
        if b - a < r.h {
            continue;
        }
        first = false;
        let sung = now >= end && whole > 0.0;
        let bright = if sung { 0.88 } else { 0.24 };
        let one = Rect::new(a, r.y, b - a, r.h);
        to.push(pill(one, round, WHITE, bright * alpha));
        if !sung && at > a {
            let done = Rect::new(a, r.y, (at - a).clamp(r.h, b - a), r.h);
            to.push(pill(done, round, hot, alpha));
        }
    }
}
