//! 解析 LRCLIB 的 Lyricsfile（YAML，1.0 草案）。
//! 規格：https://github.com/tranxuanthang/lyricsfile

use crate::{
    length,
    timing::{has_kana, weigh},
    Line, Word,
};
use saphyr::{Scalar, Yaml, YamlLoader};
use saphyr_parser::Parser;

const MAX_SIZE: usize = 2_000_000;

/// 重複的鍵和別名都視為格式錯誤：前者沒有明確意義，後者可以用來撐爆記憶體
fn load(source: &str) -> Option<Yaml<'_>> {
    let mut loader = YamlLoader::<Yaml>::default();
    loader.alias_limit(0);
    Parser::new_from_str(source).load(&mut loader, true).ok()?;
    if loader.error().is_some() {
        return None;
    }
    let mut documents = loader.into_documents();
    (documents.len() == 1).then(|| documents.remove(0))
}

fn number(v: &Yaml) -> Option<f64> {
    match v {
        Yaml::Value(Scalar::Integer(n)) => Some(*n as f64),
        Yaml::Value(Scalar::FloatingPoint(n)) => Some(n.into_inner()),
        _ => None,
    }
}

/// 版本常寫成字串
fn version(doc: &Yaml) -> Option<f64> {
    let v = doc.as_mapping_get("version")?;
    number(v).or_else(|| v.as_str()?.trim().parse().ok())
}

fn seconds(node: &Yaml, key: &str) -> Option<f64> {
    let ms = number(node.as_mapping_get(key)?)?;
    (ms.is_finite() && ms >= 0.0).then_some(ms / 1000.0)
}

fn text<'a>(node: &'a Yaml, key: &str) -> Option<&'a str> {
    node.as_mapping_get(key)?.as_str()
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect()
}

struct Sung {
    time: f64,
    end: Option<f64>,
    text: String,
}

/// 單字接起來應該等於整句。有些檔案漏了空白，就照整句的內容補回去；內容不同則放棄逐字
fn restore_spaces(words: Vec<Sung>, text: &str) -> Option<Vec<Sung>> {
    let joined: String = words.iter().map(|w| w.text.as_str()).collect();
    if joined == text {
        return Some(words);
    }
    if squash(&joined) != squash(text) {
        return None;
    }
    let mut rest = text.chars().peekable();
    let words = words.into_iter().map(|w| {
        let mut need = squash(&w.text).chars().count();
        let mut text = String::new();
        while let Some(c) = rest.next_if(|c| need > 0 || c.is_whitespace()) {
            need -= !c.is_whitespace() as usize;
            text.push(c);
        }
        Sung { text, ..w }
    });
    Some(words.filter(|w| !w.text.is_empty()).collect())
}

fn read_words(raw: Option<&Yaml>, line: &str) -> Option<Vec<Sung>> {
    let words = raw?
        .as_vec()?
        .iter()
        .map(|w| {
            Some(Sung {
                time: seconds(w, "start_ms")?,
                end: seconds(w, "end_ms"),
                text: text(w, "text").unwrap_or_default().into(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    if words.is_empty() || !words.is_sorted_by(|a, b| a.time <= b.time) {
        return None;
    }
    restore_spaces(words, line)
}

struct Draft {
    time: f64,
    end: Option<f64>,
    text: String,
    words: Option<Vec<Sung>>,
}

/// 格式不對或版本不認得時回傳空的
pub fn parse(source: &str) -> Vec<Line> {
    if source.is_empty() || length(source) > MAX_SIZE {
        return Vec::new();
    }
    let Some(doc) = load(source).filter(|d| version(d) == Some(1.0)) else {
        return Vec::new();
    };
    let Some(raw) = doc.as_mapping_get("lines").and_then(|l| l.as_vec()) else {
        return Vec::new();
    };
    let mut lines: Vec<Draft> = raw
        .iter()
        .filter_map(|l| {
            let time = seconds(l, "start_ms")?;
            let words = l.as_mapping_get("words");
            let text = match text(l, "text").map(str::trim).filter(|t| !t.is_empty()) {
                Some(text) => text.to_string(),
                None => {
                    let words = words.and_then(|w| w.as_vec()).into_iter().flatten();
                    let joined: String = words.filter_map(|w| self::text(w, "text")).collect();
                    joined.trim().into()
                }
            };
            Some(Draft {
                time,
                end: seconds(l, "end_ms"),
                words: read_words(words, &text).filter(|_| !text.is_empty()),
                text,
            })
        })
        .collect();
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));

    let japanese = lines.iter().any(|l| has_kana(&l.text));
    let starts: Vec<f64> = lines.iter().map(|l| l.time).collect();
    lines
        .into_iter()
        .enumerate()
        .map(|(i, line)| {
            // LRCLIB 轉換舊歌詞時，會把下一句的開頭填成這句的結尾，不是真的唱完的時間
            let end = line
                .end
                .filter(|&end| end > line.time && starts.get(i + 1) != Some(&end));
            let words = line.words.map(|words| close(words, line.end, japanese));
            let last = words.as_ref().and_then(|w| w.last()).map(|w| w.end);
            Line {
                time: line.time,
                end: last.map_or(end, |last| Some(last.max(end.unwrap_or(0.0)))),
                text: line.text,
                words,
                ..Default::default()
            }
        })
        .collect()
}

/// 多數檔案的單字沒有結束時間：唱到下一個字為止，但停頓很久時不要拖著
fn close(words: Vec<Sung>, line_end: Option<f64>, japanese: bool) -> Vec<Word> {
    let starts: Vec<f64> = words.iter().map(|w| w.time).collect();
    let last = words.len() - 1;
    words
        .into_iter()
        .enumerate()
        .map(|(k, w)| {
            let longest = w.time + 0.3 + weigh(&w.text, japanese) * 0.9;
            let until = starts.get(k + 1).copied().or(line_end);
            let stop = w
                .end
                .filter(|&end| end > w.time)
                .unwrap_or(until.unwrap_or(f64::INFINITY).min(longest));
            let text = if k == last {
                w.text.trim_end()
            } else {
                &w.text
            };
            Word {
                time: w.time,
                end: stop.max(w.time + 0.05),
                text: text.into(),
            }
        })
        .collect()
}
