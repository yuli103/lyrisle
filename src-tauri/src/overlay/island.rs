//! 靈動島：固定在螢幕正上方，平常只有正在唱的那句，滑鼠移上去才展開。

use super::{
    geometry::{Toolbar, View, ROUND},
    scene::{message, ripple, song, Scene, LEAST, NOTE},
    soft::{self, BARS},
    tactical::Strip,
};
use crate::render::{
    fonts::face,
    glass::Paint,
    painter::{label_style, Art, Picture, Rect, Text},
    text::{Rasterizer, Style},
    tween::Tween,
};
use lyrics::timing::is_japanese;

/// 離螢幕上緣多遠、字的上下和左右留多少
const GAP: f32 = 8.0;
const HIGH: f32 = 9.0;
const WIDE: f32 = 24.0;
/// 戰術介面展開時，上面那排標籤多高；斜切的角多大
const HEAD: f32 = 20.0;
const CUT: f32 = 9.0;
/// 戰術玻璃的封面：平常是左邊的小圓，展開後變大
const THUMB: f32 = 30.0;
const COVER: f32 = 58.0;
/// 滑鼠停多久才展開，只是經過時不要擋路；離開後多久收起
const OPEN: f64 = 0.12;
const CLOSE: f64 = 0.3;
/// 沒有歌詞多久後往上收
const REST: f64 = 2.5;
/// 平常都隱藏時，露出多少
const PEEK: f32 = 4.0;

#[derive(Clone, Debug, Default, PartialEq)]
struct Key {
    words: String,
    note: String,
    next: String,
    size: f32,
    font: String,
    room: f32,
}

#[derive(Default)]
pub struct Island {
    /// 已經有上一張，寬高才能從那裡變過來
    set: bool,
    key: Key,
    sizes: [(f32, f32); 3],
    w: Tween,
    h: Tween,
    round: Tween,
    gap: Tween,
    open: Tween,
    /// 按鈕出現的程度；邊框夠大了才開始
    buttons: Tween,
    /// 戰術玻璃：左邊的封面出現了多少
    art: Tween,
    /// 往上收了多少
    tuck: Tween,
    came: Tween,
    gone: Option<Text>,
    main: Option<Text>,
    /// 滑鼠什麼時候移上來、最後一次在上面的時間
    over: Option<f64>,
    left: f64,
    idle: Option<f64>,
    pub rect: Rect,
}

impl Island {
    pub fn moving(&self, now: f64) -> bool {
        let tweens = [
            self.w,
            self.h,
            self.round,
            self.gap,
            self.open,
            self.buttons,
            self.tuck,
            self.art,
            self.came,
        ];
        tweens.iter().any(|t| t.moving(now))
    }
}

impl Scene {
    /// 滑鼠在島上面，這時不能穿透
    pub fn on_island(&self) -> bool {
        let unlocked = !self.settings.locked;
        let over = |(x, y)| self.island.rect.contains(x, y);
        // 按著的時候也算，放開才收得到
        unlocked && (self.pressed.is_some() || !self.yielding && self.pointer.is_some_and(over))
    }

    pub(super) fn island(
        &mut self,
        text: &Rasterizer,
        size: (u32, u32),
        scale: f32,
        glass: bool,
        now: f64,
    ) -> Picture {
        let soft = self.settings.soft();
        let pictured = soft && self.keeps_cover(now);
        self.arranged = None; // 離開後要重新排版
        self.scale = scale;
        let s = scale;
        let (cw, ch) = (size.0 as f32 / s, size.1 as f32 / s);
        let t = self.sung_to(now);
        let index = self.stage.index_at(t);
        self.stage.current = index;
        let rows = &self.stage.rows;
        let row = index.and_then(|i| rows.get(i));
        let empty = rows.is_empty();
        // 最後一句後面沒有間奏的點，要看唱完了沒
        let over = index.is_some_and(|i| i + 1 == rows.len());
        let singing = row.is_some_and(|r| {
            let end = r.line.end.unwrap_or(r.line.time + 8.0);
            !r.line.rest && !(over && t > end)
        });
        // 沒有歌詞時往上收；快要唱的時候提早滑下來
        let soon = self
            .stage
            .index_at(t + 0.5)
            .is_some_and(|i| Some(i) != index && !rows[i].line.rest);
        let busy = self.tracker.playing && (singing || soon);
        let since = match busy {
            true => {
                self.island.idle = None;
                0.0
            }
            false => now - *self.island.idle.get_or_insert(now),
        };
        let words = match row {
            Some(row) => row.text.clone(),
            None if empty && since < 4.0 => message(self.lyrics.status).into(),
            None if empty => song(&self.tracker).unwrap_or("♪".into()),
            None => song(&self.tracker).unwrap_or_default(),
        };
        let note = row.map_or(String::new(), |r| self.note(&r.line));
        let next = rows.iter().skip(index.map_or(0, |i| i + 1));
        let next = next.map(|r| &r.line).find(|l| !l.rest);
        let next = next.map_or(String::new(), |l| l.text.clone());

        // ---------- 滑鼠 ----------
        let touched = self.pointer.is_some_and(|(x, y)| {
            let r = self.island.rect;
            // 收起來的時候，碰到螢幕上緣就滑下來
            r.contains(x, y) || y < 6.0 && (r.x - 40.0..r.x + r.w + 40.0).contains(&x)
        });
        let on = self.on_island() || self.unlock.visible();
        if touched || on {
            self.island.left = now;
            self.island.over.get_or_insert(now);
        } else if self.island.over.is_some_and(|o| {
            // 只是經過的不算；停過的離開一下子還不收
            self.island.left - o < OPEN || now - self.island.left > CLOSE
        }) {
            self.island.over = None;
        }
        let held = self.island.over.is_some_and(|o| now - o >= OPEN);
        let open = held && !self.settings.locked && !self.yielding;
        self.sizing &= open;
        let hidden = !held
            && match self.settings.island_hide.as_str() {
                "always" => true,
                "idle" => since >= REST,
                _ => false,
            };

        // ---------- 排版 ----------
        let em = self.settings.island_size as f32 * s;
        let key = Key {
            words,
            note,
            next,
            size: em,
            font: self.settings.face_name().into(),
            room: match soft {
                // 兩邊放封面和音量條
                true => cw - 24.0 - COVER - BARS - 60.0,
                false => cw - 24.0 - WIDE * 2.0,
            } * s,
        };
        if key.font != self.island.key.font || key.words != self.island.key.words {
            self.face = face(&key.font, !empty && is_japanese(&self.lyrics.lines));
        }
        let rest = row.is_none_or(|r| r.line.rest);
        let style = |size: f32, face| Style {
            face,
            size,
            vertical: false,
            wrap: key.room,
            spacing: if rest && row.is_some() { 0.5 } else { 0.0 },
            leading: 1.28,
            center: !soft,
            trim: false,
        };
        let main = style(if rest { em * 0.72 } else { em }, self.face);
        let small = (em * NOTE).max(LEAST * s);
        let plain = Style {
            spacing: 0.0,
            ..style(small, self.face)
        };
        let chinese = Style {
            face: face(&key.font, false),
            ..plain.clone()
        };
        let set = self.island.set;
        if key != self.island.key || !set {
            let measure = |words: &str, style: &Style| match words {
                "" => (0.0, 0.0),
                words => text.measure(words, style).unwrap_or_default(),
            };
            self.island.sizes = [
                measure(&key.words, &main),
                measure(&key.note, &chinese),
                measure(&key.next, &plain),
            ];
            if key.words != self.island.key.words {
                self.island.gone = self.island.main.take();
                self.island.came = Tween::at(if set { 0.0 } else { 1.0 });
                self.island.came.go(1.0, now, 0.42);
            }
            self.island.key = key.clone();
        }
        let [a, b, c] = self.island.sizes.map(|(w, h)| (w / s, h / s));
        let mut bar = Toolbar::default();
        // 文字的兩邊各留多少；戰術玻璃的左邊是封面，右邊是音量條
        let sides = |open: bool| match (soft, pictured, open) {
            (false, ..) => (WIDE, WIDE),
            (_, true, true) => (14.0 + COVER + 16.0, BARS + 34.0),
            (_, true, false) => (6.0 + THUMB + 11.0, BARS + 27.0),
            (_, false, _) => (22.0, BARS + 32.0),
        };
        let (left, right) = sides(open);
        let high = match soft && pictured {
            true => a.1.max(THUMB - 6.0),
            false => a.1,
        };
        let (mut w, mut h) = (a.0 + left + right, high + HIGH * 2.0);
        let (gap_b, gap_c) = (
            if b.1 > 0.0 { 3.0 } else { 0.0 },
            if c.1 > 0.0 { 7.0 } else { 0.0 },
        );
        if open {
            let width = |t: &str| text.measure(t, &label_style(f32::MAX)).map_or(0.0, |m| m.0);
            let view = View {
                w: cw,
                h: ch,
                island: true,
                unlocked: true,
                ..Default::default()
            };
            bar = view.toolbar(&self.values(), &width);
            let most = b.0.max(c.0) + left + right;
            w = w.max(most).max(bar.rect.w + 12.0);
            h += gap_b + b.1 + gap_c + c.1 + bar.rect.h - 4.0;
            if soft {
                let words = HEAD + a.1 + gap_b + b.1 + gap_c + c.1;
                let least = if pictured { COVER } else { 0.0 };
                w = w.max(420.0);
                h = HIGH + 3.0 + words.max(least) + 8.0 + soft::FOOT + bar.rect.h + 2.0;
            } else if self.settings.tactical {
                h += HEAD;
            }
        }
        self.view = View {
            w: cw,
            h: ch,
            island: true,
            unlocked: !self.settings.locked,
            ..Default::default()
        };
        w = w.clamp(84.0, cw - 8.0);
        h = h.min(ch - GAP);
        let notch = self.settings.island_shape == "notch";
        let round = match self.settings.island_shape.as_str() {
            "pill" if soft => 30.0,
            "round" if soft => 16.0,
            "pill" => 24.0,
            "round" => 12.0,
            _ => 18.0,
        };
        let gap = if notch { 0.0 } else { GAP };
        let peek = if self.settings.island_hide == "always" {
            PEEK
        } else {
            -2.0
        };
        let island = &mut self.island;
        if set {
            // 收起時等按鈕走了，邊框才縮
            let wait = if !open && island.buttons.get(now) > 0.0 {
                0.07
            } else {
                0.0
            };
            // 寬高帶一點彈性
            island.w.follow(w, now, wait, 0.5);
            island.h.follow(h, now, wait, 0.5);
            island.round.go(round, now, 0.3);
            island.gap.go(gap, now, 0.3);
            island
                .open
                .go(open as u8 as f32, now, if open { 0.4 } else { 0.22 });
            island
                .tuck
                .go(hidden as u8 as f32, now, if hidden { 0.55 } else { 0.45 });
        } else {
            (island.w, island.h) = (Tween::at(w), Tween::at(h));
            (island.round, island.gap) = (Tween::at(round), Tween::at(gap));
            island.tuck = Tween::at(hidden as u8 as f32);
            island.art = Tween::at(pictured as u8 as f32);
        }
        island.art.go(pictured as u8 as f32, now, 0.4);
        island.set = true;
        let (full_w, full_h) = (w, h);
        let (w, h) = (island.w.get(now), island.h.get(now));
        if !open {
            island.buttons.go(0.0, now, 0.1);
        } else if w >= (bar.rect.w + 8.0).min(full_w - 1.0) && h >= full_h * 0.94 {
            island.buttons.go(1.0, now, 0.24);
        }
        let up = (island.gap.get(now) + h - peek) * island.tuck.get(now);
        let rect = Rect::new((cw - w) / 2.0, island.gap.get(now) - up, w, h);
        island.rect = rect;
        // 戰術介面沒有圓角：膠囊變成斜切兩個角，圓角變成直角
        let there = self.tactical.sharp(now);
        let radius = island.round.get(now).min(h / 2.0) * (1.0 - there);
        let cut = match self.settings.island_shape.as_str() {
            "pill" => CUT * there,
            _ => 0.0,
        };
        // 貼齊上緣時，上面的圓角藏在螢幕外
        let frame = match notch {
            true => Rect::new(rect.x, rect.y - radius, rect.w, rect.h + radius),
            false => rect,
        };
        let shown = island.open.get(now);
        // 目前這句讓開上面那排標籤
        let glassy = self.tactical.soft(now);
        let settled = (rect.h - a.1) / 2.0;
        let head = match soft {
            // 收起時在正中間，展開時讓到標籤的下面
            true => {
                let open = HIGH + 3.0 + HEAD;
                settled.min(open) + (open - settled.min(open)) * shown
            }
            false => HIGH + HEAD * shown * there,
        };
        // 平常文字在封面和音量條的中間，展開後靠左
        let k = self.island.art.get(now);
        let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
        let (rest_l, rest_r) = sides(false);
        let edge = mix(rest_l, sides(true).0, shown);
        let line_up = |wide: f32| match soft {
            true => {
                let room = rect.w - rest_l - rest_r;
                let middle = rect.x + rest_l + (room - wide) / 2.0;
                mix(middle, rect.x + edge, shown)
            }
            false => (cw - wide) / 2.0,
        };

        // ---------- 底色和字 ----------
        self.animate(now);
        let covered = self.keeps_cover(now) && self.settings.island_style == "cover";
        let panel = match self.settings.island_style.as_str() {
            "none" => 0.0,
            "clear" => 0.55,
            _ => 1.0,
        };
        self.panel.go(panel, now, 0.4);
        self.tinted.go(self.has_cover() as u8 as f32, now, 0.6);
        self.frosted.go((glass && soft) as u8 as f32, now, 0.25);
        self.backdrop.go(covered as u8 as f32, now, 0.6);
        let bare = 1.0 - self.panel.get(now).min(1.0);
        let color = self.ink.map(|c| c.get(now));
        let ground = [7.0 / 255.0; 3];
        let clip = [frame.x, frame.y, frame.x + frame.w, frame.y + frame.h].map(|v| v * s);
        let base = Paint {
            color,
            ground,
            panel: self.panel.get(now).max(0.7),
            // 有底色時字直接寫在上面，沒有才需要描邊
            stroke: 0.06 * bare,
            shadow: 0.75 * bare,
            clip,
            ..Default::default()
        };
        let mut texts = Vec::new();
        let came = self.island.came.get(now);
        if let Some(old) = self.island.gone.as_ref().filter(|_| came < 1.0) {
            let mut old = old.clone();
            old.at.1 += (rect.y * s) - came * em * 0.9;
            old.paint = Paint {
                opacity: (1.0 - came * 1.7).max(0.0),
                clip,
                ..old.paint
            };
            texts.push(old);
        }
        let count = key.words.chars().count() as f32 + 1.0;
        let (mut sung, mut wave, mut dim) = (count, [0.0; 2], 0.0);
        if let Some(row) = row_at(&self.stage.rows, index).filter(|_| self.karaoke()) {
            sung = super::stage::progress(&row.line, t);
            dim = 1.0;
            if !row.line.rest {
                wave = ripple(sung, count, 1.0, t);
            }
        }
        let zoom = 0.9 + 0.1 * came;
        let (mw, mh) = self.island.sizes[0];
        let line = Text {
            text: key.words.clone(),
            style: main,
            at: (
                line_up(mw * zoom / s) * s,
                (rect.y + head) * s + mh * (1.0 - zoom) / 2.0 + (1.0 - came) * em * 0.8,
            ),
            paint: Paint {
                opacity: came,
                progress: sung,
                wave,
                dim,
                scale: zoom,
                ..base
            },
        };
        // 記的是在島裡面的位置，收上去的時候才會一起走
        let mut kept = line.clone();
        kept.at.1 -= rect.y * s;
        self.island.main = Some(kept);
        if !line.text.is_empty() {
            texts.push(line);
        }
        if shown > 0.0 {
            let mut y = rect.y + head + a.1 + gap_b;
            let parts = [(&key.note, chinese, b, 0.8), (&key.next, plain, c, 0.5)];
            for (i, (words, style, (w, h), alpha)) in parts.into_iter().enumerate() {
                if !words.is_empty() {
                    // 一行一行跟著滑下來
                    let k = ((shown - 0.18 * i as f32) / 0.6).clamp(0.0, 1.0);
                    texts.push(Text {
                        text: words.clone(),
                        style,
                        at: (line_up(w) * s, (y - (1.0 - k) * 12.0) * s),
                        paint: Paint {
                            opacity: alpha * k,
                            progress: words.chars().count() as f32 + 1.0,
                            ..base
                        },
                    });
                }
                y += h + gap_c;
            }
        }

        // ---------- 按鈕 ----------
        if open {
            let (dx, dy) = (
                (cw - bar.rect.w) / 2.0 - bar.rect.x,
                rect.y + rect.h - bar.rect.h - bar.rect.y,
            );
            bar.shift(dx, dy);
            self.regroup(bar, now);
        } else if shown > 0.0 {
            // 收起途中跟著下緣走，但不能再按
            let dy = rect.y + rect.h - self.toolbar.rect.h - self.toolbar.rect.y;
            self.toolbar.shift(0.0, dy);
        } else {
            self.toolbar = Toolbar::default();
        }
        let controls = self.island.buttons.get(now);
        let bar = self.bar(now, controls, (1.0 - controls) * 10.0);
        let bar = bar.map(|b| crate::render::painter::Bar {
            fill: 0.0,
            round: ROUND,
            ..b
        });
        // 收在螢幕上面時沒有東西可以停
        // 讓開時解鎖了也點不到，不用出現
        let unseen = self.island.tuck.get(now) > 0.0 || self.yielding;
        self.follow_unlock(text, rect, (rect.y + rect.h, true), unseen, now);
        let bar = bar.or_else(|| self.unlock_bar(now));

        let state = self.state(now);
        let strip = Strip {
            frame: rect,
            cut,
            line: Rect::new(rect.x, rect.y + head - HIGH, rect.w, a.1 + HIGH * 2.0),
            radius,
            rim: frame,
            text: rect.x + edge,
            bars: rect.x + rect.w - mix(14.0, 20.0, shown) - BARS,
            foot: rect.y + rect.h - self.toolbar.rect.h - 2.0,
            solid: self.panel.get(now),
            open: shown,
            state: &state,
        };
        let decor = self.tactical.strip(&strip, now, &|words, style| {
            text.measure(words, style).unwrap_or_default()
        });
        let art = (glassy * k > 0.0).then(|| {
            let small = THUMB.min(rect.h - 6.0);
            let side = mix(small, COVER, shown);
            let near = 6.0f32.min((rect.h - small) / 2.0);
            Art {
                rect: Rect::new(
                    rect.x + mix(near, 14.0, shown),
                    rect.y + mix((rect.h - side) / 2.0, HIGH + 5.0, shown),
                    side,
                    side,
                ),
                opacity: glassy * k,
                round: mix(0.5, 0.2, shown),
            }
        });
        Picture {
            size,
            scale,
            color,
            art,
            frost: self.frosted.get(now) * glassy,
            veil: 0.62,
            tint: self.tinted.get(now),
            soft: glassy,
            ground,
            panel: self.panel.get(now),
            backdrop: self.backdrop.get(now),
            past: self.turned.get(now),
            frame: Some((frame, radius)),
            cut,
            sharp: there > 0.5,
            radius: 14.0,
            opacity: 1.0,
            decor,
            texts,
            bar,
            ..Default::default()
        }
    }
}

fn row_at(rows: &[super::stage::Row], index: Option<usize>) -> Option<&super::stage::Row> {
    rows.get(index?)
}
