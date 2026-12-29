//! 會慢慢變到目標值的數字。時間單位是秒。

#[derive(Clone, Copy, Debug, Default)]
pub struct Tween {
    from: f32,
    to: f32,
    start: f64,
    length: f64,
    /// 稍微超過目標再回來
    bounce: bool,
}

impl Tween {
    pub fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            ..Default::default()
        }
    }

    /// 從目前的值出發；目標沒變就不重新開始
    pub fn go(&mut self, to: f32, now: f64, length: f64) {
        if length > 0.0 && to == self.to {
            return;
        }
        *self = Self {
            from: self.get(now),
            to,
            start: now,
            length,
            bounce: false,
        };
    }

    /// 和 go 一樣，但晚 delay 秒才開始，停下來時帶一點彈性
    pub fn follow(&mut self, to: f32, now: f64, delay: f64, length: f64) {
        if to == self.to {
            return;
        }
        *self = Self {
            from: self.get(now),
            to,
            start: now + delay,
            length,
            bounce: true,
        };
    }

    pub fn get(&self, now: f64) -> f32 {
        if !self.moving(now) {
            return self.to;
        }
        let left = 1.0 - ((now - self.start) / self.length).max(0.0) as f32;
        let rest = if self.bounce {
            // 最多超過 3%
            left * left * (1.9 * left - 0.9)
        } else {
            left.powi(4)
        };
        self.to + (self.from - self.to) * rest
    }

    pub fn moving(&self, now: f64) -> bool {
        now < self.start + self.length && self.from != self.to
    }
}
