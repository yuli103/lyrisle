//! 鎖定時的解鎖按鈕。滑鼠在歌詞上停一下才出現，只有按鈕本身點得到，其他地方照樣穿透。

use super::{
    geometry::{Tool, ROUND},
    scene::Scene,
};
use crate::render::{
    lang::tr,
    painter::{label_style, Bar, Button, Rect},
    text::Rasterizer,
    tween::Tween,
};

/// 滑鼠停著不動多久才出現；只是經過或在後面做事時不要冒出來
const REST: f64 = 0.8;
/// 出現後一直沒去碰，多久收起來。這次就不再出現，離開歌詞再回來才會
const STAY: f64 = 3.0;
/// 從歌詞移到按鈕的路上，離開範圍一下子沒關係
const SLIP: f64 = 0.3;
const HIGH: f32 = 32.0;
/// 離靈動島或視窗下緣多遠
const GAP: f32 = 8.0;

#[derive(Default)]
pub struct Unlock {
    rect: Rect,
    label: bool,
    shown: Tween,
    hover: Tween,
    down: Tween,
    /// 滑鼠最後在歌詞或按鈕上的時間，這次是什麼時候移上來的
    seen: f64,
    came: Option<f64>,
    /// 這次出現的時間，碰到按鈕就重新算
    since: Option<f64>,
    /// 這次已經出現過又收起來了
    spent: bool,
    /// 可以按了。按鈕剛好冒在滑鼠下面時，要先移開再回來，免得點後面的東西時誤觸
    armed: bool,
}

impl Unlock {
    pub fn moving(&self, now: f64) -> bool {
        [self.shown, self.hover, self.down]
            .iter()
            .any(|t| t.moving(now))
    }

    pub fn visible(&self) -> bool {
        self.since.is_some()
    }

    /// 現在點得到的範圍
    pub fn target(&self) -> Option<Rect> {
        (self.armed && self.since.is_some()).then_some(self.rect)
    }
}

impl Scene {
    /// 滑鼠在解鎖按鈕上，這時不能穿透
    pub fn on_unlock(&self) -> bool {
        let over = |r: Rect| self.pointer.is_some_and(|(x, y)| r.contains(x, y));
        self.pressed.is_some_and(|p| p.0 == Tool::Unlock) || self.unlock.target().is_some_and(over)
    }

    /// area 是歌詞的範圍，foot 是按鈕的上緣；quiet 是現在什麼都看不到
    pub(super) fn follow_unlock(
        &mut self,
        text: &Rasterizer,
        area: Rect,
        (foot, below): (f32, bool),
        quiet: bool,
        now: f64,
    ) {
        if !self.settings.locked || self.settings.fullscreen || quiet {
            self.unlock = Unlock::default();
            return;
        }
        let label = area.w >= 110.0;
        let wide = match label {
            true => {
                let words = text.measure(words(), &label_style(f32::MAX));
                HIGH * 0.52 + 6.0 + words.map_or(0.0, |w| w.0.ceil()) + 24.0
            }
            false => HIGH,
        };
        let pressed = self.pressed.is_some_and(|p| p.0 == Tool::Unlock);
        let (pointer, still) = (self.pointer, now - self.pointed);
        let key = &mut self.unlock;
        key.label = label;
        let y = if below { foot + GAP } else { foot - GAP - HIGH };
        // 視窗夠寬時靠右，不要蓋住中間的歌詞
        let x = match !below && area.w >= 260.0 {
            true => area.x + area.w - wide - GAP * 2.0,
            false => area.x + (area.w - wide) / 2.0,
        };
        key.rect = Rect::new(x, y, wide, HIGH);
        let over = pointer.is_some_and(|(x, y)| key.rect.contains(x, y));
        // 靈動島和下面的按鈕中間有空隙，也算在範圍裡
        let path = Rect::new(key.rect.x, area.y, wide, y - area.y);
        let near = pointer.is_some_and(|(x, y)| area.contains(x, y) || path.contains(x, y));
        if near || over && key.visible() || pressed {
            key.seen = now;
            key.came.get_or_insert(now);
        } else if now - key.seen > SLIP {
            (key.came, key.since, key.spent) = (None, None, false);
        }
        let rested = key.came.is_some_and(|came| now - came >= REST) && still >= REST;
        if key.since.is_none() && !key.spent && rested {
            (key.since, key.armed) = (Some(now), !over);
        }
        if let Some(since) = &mut key.since {
            key.armed |= !over;
            if over && key.armed || pressed {
                *since = now;
            } else if now - *since > STAY {
                (key.since, key.spent) = (None, true);
            }
        }
        let go = |tween: &mut Tween, on: bool| tween.go(on as u8 as f32, now, 0.18);
        go(&mut key.shown, key.since.is_some());
        go(&mut key.hover, over && key.armed);
        go(&mut key.down, over && pressed);
    }

    pub(super) fn unlock_bar(&self, now: f64) -> Option<Bar> {
        let key = &self.unlock;
        let opacity = key.shown.get(now);
        (opacity > 0.0).then(|| Bar {
            rect: key.rect,
            fill: 0.94,
            round: ROUND.min(HIGH / 2.0),
            opacity,
            progress: 0.0,
            track: 0.0,
            labels: Vec::new(),
            buttons: vec![Button {
                icon: Tool::Unlock.icon(),
                label: if key.label { words() } else { "" }.into(),
                rect: key.rect,
                hover: key.hover.get(now),
                down: key.down.get(now),
                strong: false,
            }],
            slider: None,
            grow: 1.0,
        })
    }
}

fn words() -> &'static str {
    tr(["解鎖", "Unlock", "ロック解除"])
}
