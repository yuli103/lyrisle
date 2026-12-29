//! 逐字歌詞庫裡的中文歌多半是簡體：比對歌名時統一成簡體，顯示時轉回繁體。

use crate::{pattern, Line, Word};
use std::sync::LazyLock;

/// 「原字 新字」的對照表，依原字排序
struct Dict(Vec<(&'static str, &'static str)>);

impl Dict {
    /// 同一個詞出現在多份詞庫時，以前面的為準
    fn new(sources: &[&'static str]) -> Self {
        let rows = sources.iter().flat_map(|s| s.lines());
        let mut rows: Vec<_> = rows.filter_map(|row| row.split_once(' ')).collect();
        rows.sort_by_key(|r| r.0);
        rows.dedup_by_key(|r| r.0);
        Self(rows)
    }

    /// s 的開頭最長能對上哪個詞
    fn longest(&self, s: &str) -> Option<(&'static str, &'static str)> {
        let mut rows = &self.0[..];
        let mut found = None;
        for (i, c) in s.char_indices() {
            let prefix = &s[..i + c.len_utf8()];
            rows = &rows[rows.partition_point(|r| r.0 < prefix)..];
            rows = &rows[..rows.partition_point(|r| r.0.starts_with(prefix))];
            match rows.first() {
                None => break,
                Some(row) if row.0 == prefix => found = Some(*row),
                Some(_) => {}
            }
        }
        found
    }

    fn convert(&self, s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        self.split(s, |from, to| out.push_str(to.unwrap_or(from)));
        out
    }

    /// 從頭切成一段一段，交給 each(原文, 換成)；一個字對不上時換成是 None
    fn split<'a>(&self, mut s: &'a str, mut each: impl FnMut(&'a str, Option<&'static str>)) {
        while let Some(c) = s.chars().next() {
            let (len, to) = match self.longest(s) {
                Some((from, to)) => (from.len(), Some(to)),
                None => (c.len_utf8(), None),
            };
            each(&s[..len], to);
            s = &s[len..];
        }
    }
}

macro_rules! dict {
    ($($name:literal),+) => {
        Dict::new(&[$(include_str!(concat!("../dict/", $name, ".txt"))),+])
    };
}

struct Converter {
    /// 先用整套詞語斷句，下一步才不會跨詞配對
    phrases: Dict,
    steps: [Dict; 2],
}

impl Converter {
    fn convert(&self, s: &str) -> String {
        static NORMAL: LazyLock<Dict> = LazyLock::new(|| dict!("CJK_Compatibility_Ideographs"));
        let s = NORMAL.convert(s);
        let mut out = String::with_capacity(s.len());
        let mut rest = String::new();
        let mut flush = |part: &mut String| {
            out.push_str(&self.steps[1].convert(&self.steps[0].convert(part)));
            part.clear();
        };
        self.phrases.split(&s, |part, phrase| {
            if phrase.is_some() {
                flush(&mut rest);
                flush(&mut part.to_string());
            } else {
                rest.push_str(part);
            }
        });
        flush(&mut rest);
        out
    }
}

static TO_CN: LazyLock<Converter> = LazyLock::new(|| Converter {
    phrases: dict!("TSPhrases"),
    steps: [
        dict!("TWVariantsRevPhrases", "TWVariantsRev"),
        dict!("TSPhrases", "TSCharacters"),
    ],
});
static TO_TW: LazyLock<Converter> = LazyLock::new(|| Converter {
    phrases: dict!("STPhrases", "STPhrases_GeneratedFromRegionalPhrases"),
    steps: [
        dict!(
            "STPhrases",
            "STPhrases_GeneratedFromRegionalPhrases",
            "STCharacters"
        ),
        dict!("TWVariantsPhrases", "TWVariants"),
    ],
});

pub fn to_simplified(s: &str) -> String {
    if s.is_ascii() {
        return s.into();
    }
    TO_CN.convert(s)
}

pub fn to_traditional(s: &str) -> String {
    TO_TW.convert(s).replace('臺', "台")
}

/// 只處理簡體中文歌；日文歌、韓文歌和原本就是繁體的歌不動
pub fn localize(lines: Vec<Line>) -> Vec<Line> {
    let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    let text = texts.join("\n");
    if pattern!(r"[\u{3040}-\u{30ff}\u{ac00}-\u{d7af}]").is_match(&text) {
        return lines;
    }
    let han = pattern!(r"\p{Script=Han}").find_iter(&text).count();
    if han == 0 {
        return lines;
    }
    let converted: Vec<char> = to_traditional(&text).chars().collect();
    let changed = text
        .chars()
        .enumerate()
        .filter(|(i, c)| converted.get(*i) != Some(c))
        .count();
    if (changed as f64) / (han as f64) < 0.05 {
        return lines;
    }
    lines.into_iter().map(convert).collect()
}

fn convert(line: Line) -> Line {
    let full: Vec<char> = to_traditional(&line.text).chars().collect();
    let same_length = full.len() == line.text.chars().count();
    // 整句一起轉才能判斷一字多義，再照原本的長度切回去
    let mut at = 0;
    let words = line.words.map(|words| {
        words
            .into_iter()
            .map(|w| {
                let from = at.min(full.len());
                at += w.text.chars().count();
                let text = if same_length {
                    full[from..at.min(full.len())].iter().collect()
                } else {
                    to_traditional(&w.text)
                };
                Word { text, ..w }
            })
            .collect()
    });
    Line {
        text: full.into_iter().collect(),
        words,
        ..line
    }
}
