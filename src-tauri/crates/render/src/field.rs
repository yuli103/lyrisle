//! 設定視窗裡可以打字的一格：內容、游標，以及放不下時顯示哪一段。

use crate::{
    panel::plain,
    text::{Rasterizer, Style},
};
use windows::{
    core::Result,
    Win32::{
        Foundation::{HGLOBAL, HWND, POINT},
        System::{
            DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::Input::Ime::*,
    },
};

/// 一格最多幾個字，貼上整篇文章時才不會卡住
const MOST: usize = 200;
const CF_UNICODETEXT: u32 = 13;

#[derive(Default)]
pub(crate) struct Field {
    pub key: String,
    /// 使用的程式給的內容；換了才蓋掉使用者打的
    pub seed: String,
    pub text: String,
    /// 游標在第幾個字前面
    at: usize,
    /// 全選，下一個字會整個換掉
    pub all: bool,
    /// 看得到的那一段，以及游標離左邊多遠
    pub shown: String,
    pub caret: f32,
    start: usize,
}

pub(crate) fn style() -> Style {
    plain(14.0)
}

/// 結尾的空白也要算，所以後面墊一個字再扣掉
fn width(text: &Rasterizer, words: &str) -> Result<f32> {
    let end = text.measure("|", &style())?.0;
    Ok(text.measure(&format!("{words}|"), &style())?.0 - end)
}

impl Field {
    pub fn new(key: &str, seed: &str) -> Self {
        Self {
            key: key.into(),
            seed: seed.into(),
            text: seed.into(),
            at: seed.chars().count(),
            ..Default::default()
        }
    }

    fn count(&self) -> usize {
        self.text.chars().count()
    }

    fn part(&self, from: usize, to: usize) -> String {
        self.text.chars().skip(from).take(to - from).collect()
    }

    pub fn insert(&mut self, words: &str) {
        if std::mem::take(&mut self.all) {
            self.text.clear();
            self.at = 0;
        }
        let room = MOST.saturating_sub(self.count());
        // 貼上的內容可能有換行
        let new: String = words
            .split(char::is_control)
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(room)
            .collect();
        self.text = self.part(0, self.at) + &new + &self.part(self.at, self.count());
        self.at += new.chars().count();
    }

    /// 刪掉游標前面（back）或後面的一個字
    pub fn erase(&mut self, back: bool) {
        if self.all {
            return self.insert("");
        }
        let from = match back {
            true if self.at == 0 => return,
            true => self.at - 1,
            false => self.at,
        };
        let count = self.count();
        self.text = self.part(0, from) + &self.part((from + 1).min(count), count);
        self.at = from;
    }

    /// 游標移動幾個字；全選時先回到選取範圍的那一端
    pub fn step(&mut self, by: isize) {
        self.at = match std::mem::take(&mut self.all) {
            true if by < 0 => 0,
            true => self.count(),
            false => self.at.saturating_add_signed(by).min(self.count()),
        };
    }

    /// 移到開頭或結尾
    pub fn end(&mut self, last: bool) {
        self.all = false;
        self.at = if last { self.count() } else { 0 };
    }

    pub fn select_all(&mut self) {
        self.all = !self.text.is_empty();
        self.at = self.count();
    }

    /// 重新決定看得到哪一段，游標一定要在裡面
    pub fn fit(&mut self, text: &Rasterizer, room: f32) -> Result<()> {
        self.start = self.start.min(self.at);
        while self.start < self.at && width(text, &self.part(self.start, self.at))? > room {
            self.start += 1;
        }
        // 刪到比較短時，把前面藏起來的放回來
        while self.start > 0 && width(text, &self.part(self.start - 1, self.count()))? <= room {
            self.start -= 1;
        }
        self.caret = width(text, &self.part(self.start, self.at))?;
        let mut last = self.count();
        while last > self.at && width(text, &self.part(self.start, last))? > room {
            last -= 1;
        }
        self.shown = self.part(self.start, last);
        Ok(())
    }

    /// 滑鼠按在離左邊多遠的地方，游標就移到最近的字中間
    pub fn point(&mut self, x: f32, text: &Rasterizer) -> Result<()> {
        self.all = false;
        let mut before = 0.0;
        let count = self.shown.chars().count();
        for i in 1..=count {
            let after = width(text, &self.part(self.start, self.start + i))?;
            if x < (before + after) / 2.0 {
                self.at = self.start + i - 1;
                return Ok(());
            }
            before = after;
        }
        self.at = self.start + count;
        Ok(())
    }
}

/// 剪貼簿裡的文字
pub(crate) fn clipboard(hwnd: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(hwnd)).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT).ok().and_then(|data| {
            let data = HGLOBAL(data.0);
            let at = GlobalLock(data) as *const u16;
            if at.is_null() {
                return None;
            }
            let units = std::slice::from_raw_parts(at, GlobalSize(data) / 2);
            let units = units.split(|u| *u == 0).next().unwrap_or_default();
            // 只用得到開頭，不必整篇都轉
            let text = String::from_utf16_lossy(&units[..units.len().min(MOST * 2)]);
            let _ = GlobalUnlock(data);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

/// 只在打字的時候開輸入法，不然按空白鍵操作其他控制項會被它攔走
pub(crate) fn allow_ime(hwnd: HWND, on: bool) {
    let flags = if on { IACE_DEFAULT } else { 0 };
    unsafe {
        let _ = ImmAssociateContextEx(hwnd, HIMC::default(), flags);
    }
}

/// 輸入法選字的視窗跟著游標，單位是實際像素
pub(crate) fn place_ime(hwnd: HWND, at: (i32, i32)) {
    let at = POINT { x: at.0, y: at.1 };
    unsafe {
        let context = ImmGetContext(hwnd);
        if context.is_invalid() {
            return;
        }
        let _ = ImmSetCompositionWindow(
            context,
            &COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: at,
                ..Default::default()
            },
        );
        let _ = ImmReleaseContext(hwnd, context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;

    #[test]
    fn typing_moving_and_erasing() {
        let mut f = Field::new("title", "歌名");
        f.insert("a b");
        f.step(-1);
        f.erase(true);
        assert_eq!(f.text, "歌名ab");
        f.end(false);
        f.erase(true); // 已經在最前面
        f.erase(false);
        assert_eq!(f.text, "名ab");
        f.end(true);
        f.erase(false); // 已經在最後面
        f.step(9);
        f.insert("😀");
        f.erase(true);
        assert_eq!(f.text, "名ab");
        f.select_all();
        f.insert("新\r\n的");
        assert_eq!((f.text.as_str(), f.all), ("新 的", false));
        f.select_all();
        f.erase(true);
        assert_eq!(f.text, "");
        f.insert(&"長".repeat(MOST * 2));
        assert_eq!(f.count(), MOST);
    }

    #[test]
    fn the_caret_stays_in_sight() {
        let bench = Bench::new();
        let text = &bench.painter.text;
        let mut f = Field::new("title", &"很長的歌名".repeat(8));
        f.fit(text, 100.0).unwrap();
        assert!(f.start > 0 && f.caret <= 100.0);
        assert!(f.text.ends_with(&f.shown));
        f.end(false);
        f.fit(text, 100.0).unwrap();
        assert_eq!((f.start, f.caret), (0, 0.0));
        assert!(f.shown.chars().count() < f.count());
        // 按在哪裡，游標就到哪裡
        f.point(1.0, text).unwrap();
        assert_eq!(f.at, 0);
        f.point(16.0, text).unwrap();
        assert_eq!(f.at, 1);
        // 空白也占位置
        let mut f = Field::new("title", "a");
        f.fit(text, 100.0).unwrap();
        let one = f.caret;
        f.insert(" ");
        f.fit(text, 100.0).unwrap();
        assert!(f.caret > one + 1.0);
        f.select_all();
        f.insert("");
        f.fit(text, 100.0).unwrap();
        assert_eq!((f.shown.as_str(), f.caret), ("", 0.0));
    }
}
