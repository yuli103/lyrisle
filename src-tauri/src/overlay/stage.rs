//! 歌詞的排列、捲動與逐字進度。單位是實際像素。

use crate::render::tween::Tween;
use lyrics::Line;

/// 接下來第一句、第二句……的不透明度
const NEXT: [f32; 4] = [0.85, 0.7, 0.55, 0.45];
const PAST: f32 = 0.4;
/// 逐句跟上：每一句比前一句晚多久、最多晚幾次、自己動多久
const LAG: f64 = 0.05;
const LAG_MOST: usize = 5;
const FOLLOW: f64 = 0.55;

/// 排列的條件
#[derive(Clone, Copy)]
pub struct Plan {
    /// 捲動方向的空間
    pub room: f32,
    /// 非目前句子的縮放
    pub rest: f32,
    /// 最多顯示幾句，0 代表不限制
    pub most: usize,
    /// 逐句跟上，而不是一起捲動
    pub follow: bool,
}

/// 歌詞本身和下面小字（翻譯、讀音）的寬和高；沒有小字時是 0
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    pub main: (f32, f32),
    pub note: (f32, f32),
}

pub struct Row {
    pub line: Line,
    /// 顯示的文字；直式會把標點換成全形，字數不變
    pub text: String,
    /// 翻譯和讀音，沒有或不顯示時是空的
    pub note: String,
    /// 沿著捲動方向占多少，以及從頭累計的位置
    pub depth: f32,
    pub start: f32,
    /// 文字本身的寬和高；要畫的時候才量
    pub size: Option<Extent>,
    /// 量深度時的寬和高，換行改變時會不一樣
    pub extent: Extent,
    /// 目前捲動了多少
    pub shift: Tween,
    pub opacity: Tween,
    pub scale: Tween,
    /// 1 代表是目前這句
    pub focus: Tween,
    /// 離目前這句越遠越模糊，1 是一句的距離
    pub blur: Tween,
    /// 1 代表已經唱過，目前這句上面要多留一點空間時往上讓
    pub past: Tween,
}

#[derive(Default)]
pub struct Stage {
    pub rows: Vec<Row>,
    /// None 代表還沒到第一句
    pub current: Option<usize>,
}

impl Stage {
    /// 換成新的歌詞；text 是要顯示的文字
    pub fn set(&mut self, lines: &[Line], text: impl Fn(&Line) -> String) {
        self.rows = lines
            .iter()
            .map(|line| Row {
                text: text(line),
                line: line.clone(),
                depth: 0.0,
                start: 0.0,
                size: None,
                extent: Extent::default(),
                note: String::new(),
                shift: Tween::default(),
                opacity: Tween::default(),
                scale: Tween::at(1.0),
                focus: Tween::default(),
                blur: Tween::default(),
                past: Tween::default(),
            })
            .collect();
        self.current = None;
    }

    /// 字級或視窗大小改變時，重新量每一句的寬和高，以及占多深。
    /// 給了 keep（現在的時間、字級變成幾倍）的話，每一句先留在畫面上原來的地方和大小，
    /// 再由 arrange 帶到新的位置
    pub fn measure(&mut self, measure: impl Fn(&Row) -> (Extent, f32), keep: Option<(f64, f32)>) {
        let mut start = 0.0;
        for i in 0..self.rows.len() {
            let (extent, depth) = measure(&self.rows[i]);
            let row = &mut self.rows[i];
            if let Some((now, zoom)) = keep {
                let middle = row.shift.get(now) + row.start + row.depth / 2.0;
                row.shift = Tween::at(middle - start - depth / 2.0);
                // 換行的地方變了，沒辦法慢慢變過去，用淡入帶過
                let loose = if zoom == 1.0 { 0.01 } else { 0.04 };
                let near = |a: (f32, f32), b: (f32, f32)| {
                    let same = |a: f32, b: f32| (a * zoom - b).abs() <= b * loose + 0.01;
                    same(a.0, b.0) && same(a.1, b.1)
                };
                row.scale = Tween::at(row.scale.get(now) / zoom);
                if !near(row.extent.main, extent.main) || !near(row.extent.note, extent.note) {
                    row.opacity = Tween::at(row.opacity.get(now) * 0.35);
                }
            }
            (row.size, row.extent, row.depth, row.start) = (None, extent, depth, start);
            start += depth;
        }
    }

    pub fn index_at(&self, t: f64) -> Option<usize> {
        self.rows
            .partition_point(|r| r.line.time <= t)
            .checked_sub(1)
    }

    /// 可以顯示的第一句和最後一句
    fn span(&self, most: usize) -> (usize, usize) {
        let end = self.rows.len().saturating_sub(1);
        if most == 0 {
            return (0, end);
        }
        let past = match most {
            0..=2 => 0,
            3..=6 => 1,
            _ => 2,
        };
        match self.current {
            Some(c) => (c.saturating_sub(past), (c + most - 1 - past).min(end)),
            None => (0, (most - 1).min(end)),
        }
    }

    /// jump 時不做動畫
    pub fn arrange(&mut self, plan: Plan, now: f64, jump: bool) {
        let Plan {
            room,
            rest,
            most,
            follow,
        } = plan;
        let (first, last) = self.span(most);
        let Some(focus) = self.rows.get(self.current.unwrap_or(0)) else {
            return;
        };
        let depth = focus.depth;
        // 空間夠時把目前這句放在靠近開頭的地方，多留位置給接下來要唱的
        let mut top = (room - depth) / 2.0;
        if depth < room {
            if room >= depth * 1.6 {
                top = room * 0.36 - depth / 2.0;
            }
            top = top.max(0.0);
        }
        // 限制句數又放得下時，整組放在中間
        if most > 0 {
            let block = self.rows[last].start + self.rows[last].depth - self.rows[first].start;
            if block <= room {
                top = (room - block) / 2.0 + focus.start - self.rows[first].start;
            }
        }
        let shift = top - focus.start;
        let time = |seconds: f64| if jump { 0.0 } else { seconds };
        let current = self.current;
        for (i, row) in self.rows.iter_mut().enumerate() {
            if follow && !jump {
                let late = i.saturating_sub(current.unwrap_or(0)).min(LAG_MOST);
                row.shift.follow(shift, now, late as f64 * LAG, FOLLOW);
            } else {
                row.shift.go(shift, now, time(0.4));
            }
            let from = row.start + shift;
            let is_current = current == Some(i);
            let opacity = match current {
                _ if is_current => 1.0,
                _ if i < first || i > last => 0.0,
                Some(c) if i < c => {
                    if from >= -1.0 {
                        PAST
                    } else {
                        0.0
                    }
                }
                // 只露出一部分也顯示，邊緣會淡出
                _ if from < room - row.depth * 0.3 => {
                    let ahead = i - current.map_or(0, |c| c + 1);
                    NEXT[ahead.min(NEXT.len() - 1)]
                }
                _ => 0.0,
            };
            row.opacity.go(opacity, now, time(0.3));
            // 字太大放不下時自動縮
            let scale = if is_current {
                (room / row.depth.max(1.0)).min(1.0)
            } else {
                rest
            };
            row.scale.go(scale, now, time(0.4));
            // 剛唱完和馬上要唱的都看得清楚
            let far = match current {
                Some(c) if i < c => c - i,
                Some(c) => i.saturating_sub(c + 1),
                None => i,
            };
            row.blur.go(far.min(3) as f32, now, time(0.4));
            let past = current.is_some_and(|c| i < c);
            row.past.go(past as u8 as f32, now, time(0.4));
            row.focus.go(is_current as u8 as f32, now, time(0.26));
        }
    }

    /// 新的歌詞從下面（直式是左邊）一句一句進來；已經排好位置才能用
    pub fn enter(&mut self, plan: Plan, distance: f32, now: f64) {
        for row in &mut self.rows {
            row.shift = Tween::at(row.shift.get(now) + distance);
            row.opacity = Tween::at(0.0);
        }
        let plan = Plan {
            follow: true,
            ..plan
        };
        self.arrange(plan, now, false);
    }

    pub fn moving(&self, now: f64) -> bool {
        self.rows.iter().any(|r| {
            [r.shift, r.opacity, r.scale, r.focus, r.blur, r.past]
                .iter()
                .any(|t| t.moving(now))
        })
    }
}

/// 唱到第幾個字，例如 3.5 是第四個字唱了一半
pub fn progress(line: &Line, t: f64) -> f32 {
    let mut at = 0.0;
    let mut sung = 0.0;
    for w in line.words.iter().flatten() {
        let count = w.text.chars().count() as f64;
        if t >= w.time {
            let part = ((t - w.time) / (w.end - w.time).max(0.001)).min(1.0);
            sung = at + count * part;
        }
        at += count;
    }
    // 著色器在前緣留了漸層，唱完時要超出一點才會完全填滿
    (sung + if sung >= at && at > 0.0 { 1.0 } else { 0.0 }) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use lyrics::Word;

    fn stage(depth: f32) -> Stage {
        let mut s = Stage::default();
        let line = |i: i32| Line {
            time: i as f64 * 4.0,
            text: format!("{i}"),
            ..Default::default()
        };
        s.set(&(0..10).map(line).collect::<Vec<_>>(), |l| l.text.clone());
        s.measure(|_| (Extent::default(), depth), None);
        s
    }

    fn plan(room: f32, most: usize) -> Plan {
        Plan {
            room,
            rest: 1.0,
            most,
            follow: false,
        }
    }

    #[test]
    fn the_current_line_is_always_fully_visible() {
        // 視窗再矮也看得到正在唱的那句
        for room in [30.0, 45.0, 60.0, 90.0, 300.0] {
            let mut s = stage(50.0);
            for (i, most) in (0..10).flat_map(|i| [0, 1, 2, 3, 5, 7].map(|m| (i, m))) {
                s.current = Some(i);
                s.arrange(plan(room, most), 0.0, true);
                let row = &s.rows[i];
                let middle = row.start + row.shift.get(0.0) + row.depth / 2.0;
                let half = row.depth * row.scale.get(0.0) / 2.0;
                assert!(
                    middle - half >= -0.01 && middle + half <= room + 0.01,
                    "{room} {i}"
                );
                assert_eq!(row.opacity.get(0.0), 1.0);
            }
        }
    }

    #[test]
    fn before_the_first_line_the_coming_lines_are_shown() {
        let mut s = stage(50.0);
        s.arrange(plan(300.0, 0), 0.0, true);
        assert_eq!(s.index_at(-1.0), None);
        assert_eq!(s.rows[0].opacity.get(0.0), NEXT[0]);
        assert_eq!(s.rows[9].opacity.get(0.0), 0.0); // 在視窗外的不用畫
    }

    #[test]
    fn a_long_window_shows_no_more_lines_than_asked() {
        for most in [1, 2, 3, 5, 7] {
            for current in [None, Some(0), Some(4), Some(9)] {
                let mut s = stage(50.0);
                s.current = current;
                s.arrange(plan(2000.0, most), 0.0, true);
                let shown = |r: &&Row| r.opacity.get(0.0) > 0.0;
                let rows: Vec<&Row> = s.rows.iter().filter(shown).collect();
                assert!(rows.len() <= most, "{most} {current:?}");
                if current == Some(4) || current.is_none() {
                    assert_eq!(rows.len(), most, "{current:?}");
                }
                // 上下留白一樣多
                let (a, b) = (rows[0], rows[rows.len() - 1]);
                let above = a.start + a.shift.get(0.0);
                let below = 2000.0 - (b.start + b.depth + b.shift.get(0.0));
                assert!((above - below).abs() < 0.01, "{most} {current:?}");
            }
        }
        let mut s = stage(50.0);
        s.current = Some(4);
        s.arrange(plan(2000.0, 0), 0.0, true);
        assert!(s.rows.iter().all(|r| r.opacity.get(0.0) > 0.0));
    }

    #[test]
    fn following_lines_never_collide_and_end_where_scrolling_ends() {
        let follow = Plan {
            follow: true,
            ..plan(500.0, 0)
        };
        let (mut a, mut b) = (stage(50.0), stage(50.0));
        a.arrange(follow, 0.0, true);
        b.arrange(plan(500.0, 0), 0.0, true);
        // 第二次在第一次還沒停下來時就換句
        for (i, start) in [(1, 1.0), (2, 1.3), (3, 4.0)] {
            (a.current, b.current) = (Some(i), Some(i));
            a.arrange(follow, start, false);
            b.arrange(plan(500.0, 0), start, false);
            for step in 0..90 {
                let t = start + step as f64 * 0.01;
                if i == 1 && t >= 1.3 {
                    break;
                }
                let at = |r: &Row| r.start + r.shift.get(t);
                for pair in a.rows.windows(2) {
                    // 每句前後本來就有留白，差一點點看不出來
                    assert!(at(&pair[1]) - at(&pair[0]) > 50.0 * 0.94, "{i} {step}");
                }
            }
            // 後面的句子還在等的時候，也要繼續重畫
            assert!(a.moving(start + 0.01) && a.moving(start + 0.7));
        }
        assert!(!a.moving(4.81));
        for (a, b) in a.rows.iter().zip(&b.rows) {
            assert_eq!(a.shift.get(4.81), b.shift.get(4.81));
        }
    }

    #[test]
    fn progress_follows_words_and_holds_during_pauses() {
        let word = |time, end, text: &str| Word {
            time,
            end,
            text: text.into(),
        };
        let line = Line {
            words: Some(vec![word(1.0, 2.0, "ab"), word(3.0, 4.0, "c")]),
            ..Default::default()
        };
        assert_eq!(progress(&line, 0.0), 0.0);
        assert_eq!(progress(&line, 1.5), 1.0);
        assert_eq!(progress(&line, 2.7), 2.0); // 兩個字中間停住
        assert!(progress(&line, 9.0) > 3.4); // 最後一個字要完全亮
    }
}
