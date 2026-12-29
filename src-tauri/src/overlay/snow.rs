//! 聖誕飄雪：雪花、積雪和雪人。雪越積越厚，雪人跟著歌曲的進度堆起來，換歌時融化重來。
//! 只算位置，單位是縮放前的 px；不記每一片雪花，暫停時才不用一直重畫。

use crate::render::{
    painter::{Mark, Place, Rect, Sheet},
    tween::Tween,
};
use std::f64::consts::TAU;

const WHITE: [f32; 3] = [0.97, 0.985, 1.0];
const SHADE: [f32; 3] = [0.70, 0.79, 0.90];
const RED: [f32; 3] = [0.80, 0.16, 0.18];
const DARK: [f32; 3] = [0.13, 0.14, 0.18];
/// 換歌時融化多久
const MELT: f64 = 1.3;

/// 雪落在哪裡
#[derive(Clone, Copy, Debug)]
pub struct Ground {
    /// 看得到雪的範圍，底部就是地面
    pub area: Rect,
    /// 雪花和積雪要多大，全螢幕比小視窗大
    pub grow: f32,
    /// 地面兩端是圓角，雪要收薄
    pub taper: bool,
    pub art: Option<Rect>,
    /// 雪人的中心和高度；放不下就沒有
    pub man: Option<(f32, f32)>,
}

#[derive(Default)]
pub struct Snow {
    song: String,
    /// 雪人堆到哪裡，0 到 1
    built: f32,
    stepped: f64,
    settling: bool,
    /// 上一首的雪人：堆到哪裡、什麼時候開始融化
    gone: Option<(f32, f64)>,
    falling: Tween,
    there: Tween,
}

fn ease(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// p 在 a 到 b 之間走了多少
fn part(p: f32, a: f32, b: f32) -> f32 {
    ((p - a) / (b - a)).clamp(0.0, 1.0)
}

/// 每片雪花固定的亂數，0 到 1
fn chance(i: usize, salt: u32) -> f32 {
    let mut n = (i as u32).wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
    n = (n ^ (n >> 12)).wrapping_mul(0x297A_2D39);
    ((n ^ (n >> 15)) >> 8) as f32 / (1 << 24) as f32
}

fn dot(x: f32, y: f32, r: f32, color: [f32; 3], alpha: f32) -> Mark {
    Mark::Fill {
        rect: Rect::new(x - r, y - r, r * 2.0, r * 2.0),
        radius: r,
        color,
        alpha,
        line: 0.0,
    }
}

fn shape(points: Vec<(f32, f32)>, color: [f32; 3]) -> Mark {
    Mark::Shape {
        points,
        color,
        alpha: 1.0,
    }
}

/// 飄在範圍裡的雪花；shown 決定這個位置看不看得到
pub fn flakes(
    area: Rect,
    count: usize,
    grow: f32,
    now: f64,
    alpha: f32,
    shown: impl Fn(f32, f32) -> bool,
) -> Vec<Mark> {
    let one = |i: usize| {
        let near = chance(i, 1);
        let r = (0.9 + 2.1 * near * near) * grow;
        let tall = (area.h + r * 4.0) as f64;
        let speed = ((16.0 + 34.0 * near) * grow) as f64;
        let y = (now * speed + chance(i, 2) as f64 * tall).rem_euclid(tall) as f32 - r * 2.0;
        // 左右搖擺，近的擺得大
        let turn = (now * (0.35 + 0.5 * chance(i, 3) as f64)).rem_euclid(TAU) as f32;
        let sway = (turn + chance(i, 4) * 6.28).sin() * (5.0 + 13.0 * near) * grow;
        let x = (chance(i, 5) * area.w + sway).rem_euclid(area.w.max(1.0));
        shown(area.x + x, area.y + y).then(|| {
            let alpha = alpha * (0.35 + 0.55 * near);
            dot(area.x + x, area.y + y, r, WHITE, alpha)
        })
    };
    (0..count).filter_map(one).collect()
}

impl Snow {
    /// 每張畫面先呼叫一次。done 是歌曲播到哪裡，0 到 1
    pub fn step(&mut self, on: bool, playing: bool, song: &str, done: f32, now: f64) {
        self.there.go(on as u8 as f32, now, 1.2);
        self.falling.go((on && playing) as u8 as f32, now, 1.6);
        if song != self.song {
            if self.built > 0.02 {
                self.gone = Some((self.built, now));
            }
            (self.song, self.built) = (song.into(), 0.0);
        }
        self.gone = self.gone.filter(|g| now < g.1 + MELT);
        // 最後留一點時間，讓人看到堆好的樣子
        let to = if self.gone.is_some() {
            0.0
        } else {
            (done / 0.96).clamp(0.0, 1.0)
        };
        // 剛打開或拖進度條時很快地堆過去，不是突然出現
        let since = (now - self.stepped).max(0.0) as f32;
        self.stepped = now;
        let left = to - self.built;
        self.settling = left.abs() > 0.004;
        self.built = match self.settling {
            true => self.built + left * (1.0 - (-since * 3.0).exp()),
            false => to,
        };
    }

    pub fn moving(&self, now: f64) -> bool {
        let there = self.there.get(now) > 0.0 || self.there.moving(now);
        there && (self.settling || self.gone.is_some() || self.falling.moving(now))
    }

    pub fn falling(&self, now: f64) -> f32 {
        self.falling.get(now)
    }

    /// 雪積了多厚，0 到 1
    pub fn level(&self, now: f64) -> f32 {
        let pile = |built: f32| (built / 0.6).min(1.0).powf(0.7);
        let old = self.gone.map_or(0.0, |(built, start)| {
            pile(built) * (1.0 - ease(((now - start) / MELT) as f32))
        });
        old.max(pile(self.built)) * self.there.get(now)
    }

    /// 地上、封面上的雪和雪人，再加上飄著的雪花
    pub fn sheet(&self, ground: &Ground, opacity: f32, now: f64) -> Option<Sheet> {
        let there = self.there.get(now);
        if there <= 0.0 || opacity <= 0.0 {
            return None;
        }
        let (area, grow) = (ground.area, ground.grow);
        let mut marks = Vec::new();
        let level = self.level(now);
        if level > 0.0 {
            let high = if ground.taper {
                (area.h * 0.08).min(15.0)
            } else {
                area.h * 0.05
            };
            // 後面一道偏藍、前面一道白，才有厚度
            marks.push(ridge(ground, high * level * 1.35, 2.1, SHADE));
            if let Some(art) = ground.art {
                marks.push(cap(&art, art.w * 0.035 * level));
            }
        }
        let floor = area.y + area.h;
        if let Some((x, size)) = ground.man {
            // 從畫面外的那一側滾進來
            let side = if x > area.x + area.w / 2.0 { 1.0 } else { -1.0 };
            let edge = if side > 0.0 { area.x + area.w } else { area.x };
            let travel = (edge - x).abs() + size * 0.5;
            if let Some((built, start)) = self.gone {
                let k = ease(((now - start) / MELT) as f32);
                let mut old = snowman(x, floor, size, side, travel, built);
                for m in &mut old {
                    // 縮小並往下沉，就像融掉
                    m.put(&Place {
                        x: x * k,
                        y: floor * k,
                        zoom: 1.0 - k,
                    });
                    m.fade(1.0 - k * k);
                }
                marks.extend(old);
            }
            let mut new = snowman(x, floor, size, side, travel, self.built);
            new.iter_mut().for_each(|m| m.fade(there));
            marks.extend(new);
        }
        if level > 0.0 {
            let high = if ground.taper {
                (area.h * 0.06).min(11.0)
            } else {
                area.h * 0.034
            };
            marks.push(ridge(ground, high * level, 0.4, WHITE));
        }
        let falling = self.falling.get(now) * there;
        if falling > 0.0 {
            let count = (area.w * area.h / (5200.0 * grow * grow)).clamp(16.0, 170.0);
            marks.extend(flakes(area, count as usize, grow, now, falling, |_, _| {
                true
            }));
        }
        Some(Sheet {
            clip: area,
            opacity,
            marks,
        })
    }
}

/// 地上起伏的雪
fn ridge(ground: &Ground, high: f32, seed: f32, color: [f32; 3]) -> Mark {
    let (area, grow) = (ground.area, ground.grow);
    let floor = area.y + area.h;
    let count = (area.w / (7.0 * grow)).ceil().max(2.0) as usize;
    let mut points = vec![(area.x, floor)];
    points.extend((0..=count).map(|i| {
        let x = area.w * i as f32 / count as f32;
        let u = x / (110.0 * grow);
        let wave = 0.68 + 0.2 * (u + seed).sin() + 0.12 * (u * 2.3 + seed * 3.0).sin();
        let end = match ground.taper {
            true => ease(x.min(area.w - x) / 26.0),
            false => 1.0,
        };
        (area.x + x, floor - high * wave * end)
    }));
    points.push((area.x + area.w, floor));
    shape(points, color)
}

/// 封面上緣的雪，往下垂一點，兩端是圓的
fn cap(art: &Rect, deep: f32) -> Mark {
    let count = 40;
    let line = |i: usize| {
        // 兩端的點密一點，才會是圓的
        let u = 0.5 - (std::f32::consts::PI * i as f32 / count as f32).cos() / 2.0;
        let end = (1.0 - (2.0 * u - 1.0).powi(6)).max(0.0).sqrt();
        (art.x - deep * 0.3 + (art.w + deep * 0.6) * u, u * 9.0, end)
    };
    let mut points: Vec<(f32, f32)> = (0..=count)
        .map(|i| {
            let (x, u, end) = line(i);
            let wave = 0.75 + 0.17 * u.sin() + 0.08 * (u * 2.7).sin();
            (x, art.y - deep * wave * end)
        })
        .collect();
    points.extend((0..=count).rev().map(|i| {
        let (x, u, end) = line(i);
        let wave = 0.32 + 0.24 * (u * 2.1 + 1.0).sin();
        (x, art.y + deep * wave * end)
    }));
    shape(points, WHITE)
}

/// 一顆有陰影的雪球；turn 是滾了幾弧度，still 是停下來的程度
fn ball(to: &mut Vec<Mark>, (x, y): (f32, f32), r: f32, turn: f32, still: f32) {
    to.push(dot(x, y, r, SHADE, 1.0));
    to.push(dot(
        x - r * 0.05,
        y - r * 0.06,
        r * 0.93,
        [0.88, 0.93, 0.98],
        1.0,
    ));
    to.push(dot(x - r * 0.15, y - r * 0.18, r * 0.72, WHITE, 1.0));
    for i in 0..3 {
        let at = turn + i as f32 * 2.1;
        let (dx, dy) = (at.cos() * r * 0.55, at.sin() * r * 0.55);
        to.push(dot(x + dx, y + dy, r * 0.1, SHADE, 0.55 * (1.0 - still)));
    }
}

/// p 是堆到哪裡。先滾出身體，再滾兩顆疊上去，然後是臉、圍巾、手和聖誕帽
fn snowman(x: f32, floor: f32, size: f32, side: f32, travel: f32, p: f32) -> Vec<Mark> {
    let mut to = Vec::new();
    let radii = [0.27, 0.195, 0.145].map(|r| r * size);
    // 每顆疊好後的中心，互相壓進去一點
    let mut rests = [0.0; 3];
    let mut top = floor + radii[0] * 0.12;
    for (rest, r) in rests.iter_mut().zip(radii) {
        *rest = top - r;
        top = *rest - r * 0.8;
    }
    for (i, (from, till)) in [(0.02, 0.32), (0.32, 0.55), (0.55, 0.72)]
        .into_iter()
        .enumerate()
    {
        let k = part(p, from, till);
        if k <= 0.0 {
            continue;
        }
        let hop = if i == 0 { 0.0 } else { ease(part(k, 0.9, 1.0)) };
        let roll = part(k, 0.0, if i == 0 { 1.0 } else { 0.88 });
        // 越滾越大；疊之前先停在身體旁邊
        let r = radii[i] * (0.28 + 0.72 * roll);
        let stop = if i == 0 {
            0.0
        } else {
            side * (radii[0] + radii[i]) * 1.02
        };
        let away = stop + side * travel * (1.0 - roll);
        let (gx, gy) = (x + away * (1.0 - hop), floor - r * 0.9);
        let y = gy + (rests[i] - gy) * hop - (hop * std::f32::consts::PI).sin() * size * 0.12;
        let y = if i == 0 {
            gy + (rests[0] - gy) * roll
        } else {
            y
        };
        ball(
            &mut to,
            (gx, y),
            r,
            side * away / r.max(1.0),
            if i == 0 { roll.powi(8) } else { hop },
        );
    }
    let (body, middle, head) = (rests[0], rests[1], rests[2]);
    let r = radii[2];
    let pop = |k: f32| ease(k) * (1.0 + 0.35 * (k * std::f32::consts::PI).sin());
    let buttons = pop(part(p, 0.73, 0.75));
    for (cx, cy) in [
        (x, middle - radii[1] * 0.25),
        (x, middle + radii[1] * 0.3),
        (x, body - radii[0] * 0.35),
    ] {
        to.push(dot(cx, cy, size * 0.016 * buttons, DARK, 1.0));
    }
    let eyes = pop(part(p, 0.75, 0.77));
    for s in [-1.0, 1.0] {
        to.push(dot(
            x + s * r * 0.34,
            head - r * 0.12,
            r * 0.11 * eyes,
            DARK,
            1.0,
        ));
    }
    let nose = pop(part(p, 0.77, 0.79));
    if nose > 0.0 {
        let tip = (x - side * r * 0.95 * nose, head + r * 0.3);
        let points = vec![(x, head + r * 0.06), tip, (x, head + r * 0.34)];
        to.push(shape(points, [0.95, 0.50, 0.15]));
    }
    // 手臂從身體裡伸出來
    let arms = ease(part(p, 0.80, 0.84));
    if arms > 0.0 {
        for s in [-1.0, 1.0] {
            let from = (x + s * radii[1] * 0.8, middle - radii[1] * 0.1);
            let end = |k: f32, up: f32| (from.0 + s * size * k * arms, from.1 - size * up * arms);
            let thick = size * 0.012;
            let mut stick = |a: (f32, f32), b: (f32, f32)| {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let long = dx.hypot(dy).max(0.001);
                let (nx, ny) = (-dy / long * thick, dx / long * thick);
                let points = vec![
                    (a.0 + nx, a.1 + ny),
                    (b.0 + nx * 0.5, b.1 + ny * 0.5),
                    (b.0 - nx * 0.5, b.1 - ny * 0.5),
                    (a.0 - nx, a.1 - ny),
                ];
                to.push(shape(points, [0.36, 0.24, 0.16]));
            };
            stick(from, end(0.24, 0.13));
            stick(end(0.16, 0.087), end(0.19, 0.17));
        }
    }
    let scarf = ease(part(p, 0.85, 0.89));
    if scarf > 0.0 {
        let neck = head + r * 0.86;
        let wide = r * 1.75 * scarf;
        let high = r * 0.36;
        let tail = x + side * r * 0.42;
        let long = r * 1.05 * part(scarf, 0.5, 1.0);
        to.push(shape(
            vec![
                (tail - r * 0.17, neck),
                (tail + r * 0.17, neck),
                (tail + r * 0.24, neck + long),
                (tail - r * 0.10, neck + long),
            ],
            RED.map(|c| c * 0.86),
        ));
        to.push(Mark::Fill {
            rect: Rect::new(x - wide / 2.0, neck - high / 2.0, wide, high),
            radius: high / 2.0,
            color: RED,
            alpha: 1.0,
            line: 0.0,
        });
    }
    // 聖誕帽從上面掉下來，戴好前彈一下
    let k = part(p, 0.92, 0.97);
    if k > 0.0 {
        let fall = 1.0 - ease(k);
        let brim = head - r * 0.62 - fall * size * 0.5 - (k * 9.4).sin().abs() * fall * r * 0.5;
        let tip = (x + side * r * 0.95, brim - r * 0.62);
        to.push(shape(
            vec![
                (x - side * r * 0.72, brim),
                (x - side * r * 0.42, brim - r * 0.72),
                (x + side * r * 0.12, brim - r * 1.18),
                (x + side * r * 0.62, brim - r * 1.02),
                tip,
                (x + side * r * 0.62, brim - r * 0.62),
                (x + side * r * 0.72, brim),
            ],
            RED,
        ));
        to.push(Mark::Fill {
            rect: Rect::new(x - r * 0.86, brim - r * 0.17, r * 1.72, r * 0.36),
            radius: r * 0.18,
            color: WHITE,
            alpha: 1.0,
            line: 0.0,
        });
        to.push(dot(tip.0, tip.1, r * 0.2, WHITE, 1.0));
    }
    to
}
