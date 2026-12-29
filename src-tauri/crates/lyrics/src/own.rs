//! 使用者自己指定的歌詞：手動搜尋後挑的一份，或匯入的 LRC 檔。

use crate::{lrclib::parse_lrc, Line, Version};
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hash, Hasher};

/// 一般的 LRC 只有幾十 KB，超過這個大小多半選錯檔案
pub const MAX_BYTES: u64 = 2_000_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub id: String,
    /// 從檔案匯入，而不是從 LRCLIB 挑的
    #[serde(default)]
    pub imported: bool,
    pub lines: Vec<Line>,
}

impl Own {
    pub fn version(&self) -> Version {
        Version {
            id: self.id.clone(),
            source: if self.imported { "LRC" } else { "LRCLIB" },
            lines: self.lines.clone(),
            instrumental: false,
            diff: 0.0,
            exact: true,
            artist: true,
            alias: false,
            same_name: true,
            sure: true,
        }
    }
}

/// 網路上的 LRC 有各種編碼：有 BOM 或本來就是 UTF-8 就照它，否則用內容猜
fn decode(bytes: &[u8]) -> String {
    if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding.decode(bytes).0.into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.into();
    }
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    let encoding = detector.guess(None, chardetng::Utf8Detection::Deny);
    encoding.decode(bytes).0.into_owned()
}

/// 同一個時間剛好有兩行時，慣例是原文在前、翻譯在後
fn pair(lines: Vec<Line>) -> Vec<Line> {
    let mut out = Vec::with_capacity(lines.len());
    for same in lines.chunk_by(|a, b| a.time == b.time) {
        match same {
            [line, note] if !line.text.is_empty() && !note.text.is_empty() => out.push(Line {
                translation: Some(note.text.clone()),
                ..line.clone()
            }),
            _ => out.extend_from_slice(same),
        }
    }
    out
}

/// 讀 LRC 檔的內容；沒有時間標記的話回傳 None
pub fn import(bytes: &[u8]) -> Option<Own> {
    let text = decode(bytes);
    let lines = pair(parse_lrc(&text.replace("\r\n", "\n").replace('\r', "\n")));
    if lines.iter().all(|l| l.text.is_empty()) {
        return None;
    }
    let mut hash = DefaultHasher::new();
    text.hash(&mut hash);
    Some(Own {
        id: format!("file:{:016x}", hash.finish()),
        imported: true,
        lines,
    })
}
