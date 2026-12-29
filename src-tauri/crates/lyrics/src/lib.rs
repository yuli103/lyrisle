//! 歌詞的搜尋、比對、逐字推算與播放進度推算。不依賴 Windows，也不直接連網。

pub mod chinese;
pub mod demo;
pub mod lrclib;
pub mod lyricsfile;
pub mod matching;
pub mod own;
pub mod search;
pub mod session;
pub mod timing;
pub mod tracker;
pub mod ttml;
pub mod web;
pub mod wordlyrics;

use serde::{Deserialize, Serialize};

/// 一個字（或一個音節）唱的時間，單位是秒
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub time: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub time: f64,
    #[serde(default)]
    pub end: Option<f64>,
    pub text: String,
    #[serde(default)]
    pub words: Option<Vec<Word>>,
    /// 間奏提示，不是歌詞
    #[serde(default)]
    pub rest: bool,
    /// 中文翻譯與羅馬拼音，只有 AMLL 的歌詞才有
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roman: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: String,
    /// 秒；還不知道時是 0
    #[serde(default)]
    pub duration: f64,
}

/// 一份可以選用的歌詞
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub id: String,
    pub source: &'static str,
    pub lines: Vec<Line>,
    pub instrumental: bool,
    /// 和這首歌差幾秒
    pub diff: f64,
    pub exact: bool,
    /// 歌手相符
    pub artist: bool,
    /// 歌手可能只是寫法不同
    pub alias: bool,
    pub same_name: bool,
    /// AMLL：歌手相符，不用另外核對
    pub sure: bool,
}

pub struct Reply {
    pub status: u16,
    pub text: String,
}

/// 小於等於 1 個 UTF-16 單位的長度判斷沿用原本 JavaScript 版的算法
fn length(s: &str) -> usize {
    s.encode_utf16().count()
}

#[macro_export]
#[doc(hidden)]
macro_rules! pattern {
    ($re:expr) => {{
        static RE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($re).unwrap());
        &*RE
    }};
}

/// 測試用：這裡的非同步函式不等待任何東西時，直接跑完
#[doc(hidden)]
pub fn run<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
    }
}
