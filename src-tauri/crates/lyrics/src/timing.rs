//! 整理每一句的起訖時間；沒有逐字時間的歌，在這裡推算。

use crate::{pattern, Line, Word};

/// 空檔超過這個秒數才顯示間奏提示
const REST_GAP: f64 = 4.0;
/// 推算時每個音最多唱這麼久，避免長間奏把字拖得很慢
const MAX_UNIT: f64 = 0.45;
/// 一句通常不會剛好唱到下一句開始
const FILL: f64 = 0.92;
const SMALL_KANA: &str = "ぁぃぅぇぉゃゅょゎァィゥェォャュョヮ";

pub fn has_kana(s: &str) -> bool {
    s.contains(|c| ('\u{3040}'..='\u{30ff}').contains(&c))
}

fn silent(s: &str) -> bool {
    pattern!(r"^[\s\p{P}\p{S}]+$").is_match(s)
}

fn small(s: &str) -> bool {
    s.contains(|c| SMALL_KANA.contains(c))
}

/// 是不是日文歌。中文歌偶爾夾一個「の」或一句日文不算，所以看假名占的比例
pub fn is_japanese(lines: &[Line]) -> bool {
    let count =
        |re: &regex::Regex| -> usize { lines.iter().map(|l| re.find_iter(&l.text).count()).sum() };
    let kana = count(pattern!(r"[\u{3041}-\u{3096}\u{30a1}-\u{30fa}]"));
    let han = count(pattern!(r"\p{Script=Han}"));
    kana > 0 && kana as f64 >= (kana + han) as f64 * 0.15
}

/// 適不適合直排：只有日文歌，而且整首沒有英文單字，因為直排時英文會橫躺
pub fn is_vertical(lines: &[Line]) -> bool {
    is_japanese(lines)
        && !lines
            .iter()
            .any(|l| pattern!(r"\p{Script=Latin}{2}").is_match(&l.text))
}

/// 中日韓文一字一格，英文一個單字一格；標點和空白併到前一格
pub fn split_units(text: &str) -> Vec<String> {
    let mut units: Vec<String> = Vec::new();
    for piece in pattern!(r"(?s)[A-Za-z0-9\u{c0}-\u{24f}\u{400}-\u{4ff}'’-]+|.").find_iter(text) {
        let piece = piece.as_str();
        match units.last_mut() {
            Some(last) if silent(piece) || small(piece) => last.push_str(piece),
            _ => units.push(piece.into()),
        }
    }
    units
}

/// 大約有幾個音
pub fn weigh(unit: &str, japanese: bool) -> f64 {
    let mut w = 0.0;
    for c in pattern!(r"[A-Za-z\u{c0}-\u{24f}'’-]+|[0-9]|\S").find_iter(unit) {
        let c = c.as_str();
        w += if pattern!(r"^[A-Za-z\u{c0}-\u{24f}]").is_match(c) {
            let vowels = pattern!(r"(?i)[aeiouy\u{e0}-\u{ff}]+").find_iter(c).count();
            vowels.max(1) as f64
        } else if small(c) {
            0.3
        } else if silent(c) {
            0.4
        } else if japanese && pattern!(r"\p{Script=Han}").is_match(c) {
            1.7 // 日文漢字平均不只一個音
        } else {
            1.0
        };
    }
    if w == 0.0 {
        0.4
    } else {
        w
    }
}

fn estimate_words(line: &Line, end: f64, japanese: bool) -> Vec<Word> {
    let units = split_units(&line.text);
    let weights: Vec<f64> = units.iter().map(|u| weigh(u, japanese)).collect();
    let total: f64 = weights.iter().sum();
    let per = ((end - line.time) * FILL / total).min(MAX_UNIT);
    let mut t = line.time;
    units
        .into_iter()
        .zip(weights)
        .map(|(text, weight)| {
            let time = t;
            t += weight * per;
            Word { time, end: t, text }
        })
        .collect()
}

fn rest(time: f64, end: f64) -> Line {
    let step = (end - time) / 3.0;
    let dot = |i: f64| Word {
        text: "●".into(),
        time: time + step * i,
        end: time + step * (i + 1.0),
    };
    Line {
        time,
        end: Some(end),
        text: String::new(),
        words: Some(vec![dot(0.0), dot(1.0), dot(2.0)]),
        rest: true,
        ..Default::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Timing {
    Exact,
    #[default]
    Estimated,
}

/// 補上結束時間、間奏和逐字時間。回傳的每一句都有 end 和 words
pub fn finish(lines: &[Line], duration: f64) -> (Vec<Line>, Timing) {
    let sung: Vec<&Line> = lines.iter().filter(|l| !l.text.is_empty()).collect();
    let Some(first) = sung.first() else {
        return (Vec::new(), Timing::Estimated);
    };
    let japanese = sung.iter().any(|l| has_kana(&l.text));
    let exact = sung.iter().any(|l| l.words.is_some());
    let mut out = Vec::new();
    if first.time > REST_GAP {
        out.push(rest(0.0, first.time));
    }
    for (i, line) in sung.iter().enumerate() {
        let next = sung.get(i + 1);
        // LRC 的空行代表這句唱完了
        let blank = lines.iter().find(|l| {
            l.text.is_empty() && l.time > line.time && next.is_none_or(|n| l.time < n.time)
        });
        let limit = next.map_or(duration.max(line.time + 6.0), |n| n.time);
        let known = line.end.or(blank.map(|b| b.time));
        let most = match line.end {
            Some(end) if end != 0.0 => f64::INFINITY,
            _ => limit,
        };
        let end = known.unwrap_or(limit).min(most).max(line.time + 0.2);
        let words = match &line.words {
            Some(words) => words.clone(),
            None => estimate_words(line, end, japanese),
        };
        out.push(Line {
            end: Some(end),
            words: Some(words),
            ..(*line).clone()
        });
        if let (Some(next), Some(_)) = (next, known) {
            if next.time - end > REST_GAP {
                out.push(rest(end, next.time));
            }
        }
    }
    let timing = if exact {
        Timing::Exact
    } else {
        Timing::Estimated
    };
    (out, timing)
}
