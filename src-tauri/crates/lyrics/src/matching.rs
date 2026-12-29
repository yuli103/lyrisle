//! 判斷「是不是同一首歌」。原則是寧可找不到，也不要配錯。

use crate::{chinese::to_simplified, length, pattern, Line};
use regex::Regex;
use std::{collections::HashSet, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

/// 有沒有中日韓文字
pub fn has_cjk(s: &str) -> bool {
    pattern!(r"[\u{3040}-\u{30ff}\u{3400}-\u{9fff}\u{ac00}-\u{d7af}]").is_match(s)
}

pub fn clean(s: &str) -> String {
    let normal: String = s.nfkc().collect();
    to_simplified(&normal).to_lowercase().trim().into()
}

/// 比對用的字串：統一簡繁、大小寫與全半形，去掉標點。整個都是符號的歌名保留原樣
pub fn norm(s: &str) -> String {
    let c = clean(s);
    let bare = pattern!(r"[\p{P}\p{S}\s]").replace_all(&c, "").into_owned();
    if bare.is_empty() {
        c
    } else {
        bare
    }
}

fn list(patterns: &[&str]) -> Vec<Regex> {
    patterns.iter().map(|p| Regex::new(p).unwrap()).collect()
}

/// 不影響「是哪首歌」的附註
static NOISE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    list(&[
        r"(?i)^(feat|ft|featuring|with|from|prod)(?-u:\b)",
        r"(?i)(?-u:\b)(remaster(ed)?|version|ver|edit|mix|remix|live|mono|stereo|deluxe|bonus|explicit|clean|theme|acoustic|unplugged|instrumental|karaoke|cover|off vocal|tv size|size|opening|ending|op|ed|ost|soundtrack|sped up|slowed)(?-u:\b)",
        "主題曲|主题曲|片尾曲|片頭曲|片头曲|插曲|原聲|原声|伴奏|現場|现场|演唱會|演唱会|翻唱|翻自|電視劇|电视剧|電影|电影|オープニング|エンディング|主題歌|ライブ|バージョン",
    ])
});
/// 這些版本的時間軸通常和原版不同
static VARIANTS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    list(&[
        r"(?i)(?-u:\b)live(?-u:\b)|现场|演唱会|ライブ",
        r"(?i)(?-u:\b)remix(?-u:\b)",
        r"(?i)(?-u:\b)(acoustic|unplugged)(?-u:\b)",
        r"(?i)(?-u:\b)(instrumental|off vocal|karaoke)(?-u:\b)|伴奏",
        r"(?i)(?-u:\b)cover(?-u:\b)|翻唱|翻自",
        r"(?i)(?-u:\b)(tv size|short ver)",
        r"(?i)(?-u:\b)(sped up|slowed)(?-u:\b)",
    ])
});
/// 不同語言的版本長度通常一樣，只能靠標示分辨
static LANGUAGES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    list(&[
        r"(?i)(?-u:\b)(english|eng)(?-u:\b)|英文|英语|英語",
        r"(?i)(?-u:\b)(korean|kor)(?-u:\b)|韩文|韩语|韓国語",
        r"(?i)(?-u:\b)(japanese|jpn?)(?-u:\b)|日文|日语|日本語",
        r"(?i)(?-u:\b)(chinese|mandarin)(?-u:\b)|中文|国语|华语|中国語",
        r"(?i)(?-u:\b)cantonese(?-u:\b)|粤语",
    ])
});

fn is_noise(s: &str) -> bool {
    let simple = to_simplified(s);
    NOISE.iter().any(|n| n.is_match(s)) || LANGUAGES.iter().any(|n| n.is_match(&simple))
}

/// 只看附註裡的字：歌名本身叫 Live 不算現場版
fn flags(patterns: &[Regex], title: &str) -> String {
    let t = clean(title);
    let mut notes: Vec<&str> = pattern!(r"[(\[【「『〈]([^)\]】」』〉]*)[)\]】」』〉]")
        .captures_iter(&t)
        .map(|c| c.get(1).unwrap().as_str())
        .collect();
    if let Some(tail) = pattern!(r"\s-\s(.+)$").captures(&t) {
        notes.push(tail.get(1).unwrap().as_str());
    }
    let notes = notes.join(" | ");
    patterns
        .iter()
        .map(|p| if p.is_match(&notes) { '1' } else { '0' })
        .collect()
}

pub fn variant(title: &str) -> String {
    flags(&VARIANTS, title)
}

pub fn language(title: &str) -> String {
    flags(&LANGUAGES, title)
}

pub fn clean_title(title: &str) -> String {
    let t: String = title.nfkc().collect();
    let keep = |c: &regex::Captures, note: &str| {
        if is_noise(note) {
            String::new()
        } else {
            c[0].to_string()
        }
    };
    let head = pattern!(r"\s+-\s+(.+)$").replace(&t, |c: &regex::Captures| keep(c, &c[1]));
    let cleaned = pattern!(r"\s*[(\[【「『〈]([^)\]】」』〉]*)[)\]】」』〉]")
        .replace_all(&head, |c: &regex::Captures| keep(c, c[1].trim()));
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        t.trim()
    } else {
        cleaned
    }
    .into()
}

fn script(s: &str) -> Option<bool> {
    if has_cjk(s) {
        Some(true)
    } else {
        s.contains(|c: char| c.is_ascii_alphabetic())
            .then_some(false)
    }
}

fn translated(a: &str, b: &str) -> bool {
    matches!((script(a), script(b)), (Some(a), Some(b)) if a != b)
}

/// 一首歌可能的寫法。「夜空 (Night Sky)」拆成 main「夜空」和 alt「Night Sky」；
/// 「Story (Part 1)」不拆，否則會配到 Part 2
#[derive(Clone, Debug, PartialEq)]
pub struct Forms {
    pub main: Vec<String>,
    pub whole: Vec<String>,
    pub alt: Vec<String>,
}

pub fn title_forms(title: &str) -> Forms {
    let c = clean_title(title);
    let pair = pattern!(r"^(.+?)\s*[(\[【](.+?)[)\]】]\s*$")
        .captures(&c)
        .or_else(|| pattern!(r"^(.+?)\s+[-/|]\s+(.+)$").captures(&c))
        .map(|p| (p.get(1).unwrap().as_str(), p.get(2).unwrap().as_str()))
        .filter(|(a, b)| translated(a, b));
    let mut main = vec![title, &c];
    main.extend(pair.map(|p| p.0));
    Forms {
        whole: unique([title, &c].into_iter().map(norm)),
        main: unique(main.into_iter().map(norm)),
        alt: unique(pair.into_iter().map(|p| norm(p.1))),
    }
}

fn unique(items: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in items {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// alt 只能對上另一首的完整歌名：兩首歌副標題相同不代表是同一首
pub fn forms_match(a: &Forms, b: &Forms) -> bool {
    let hit = |x: &[String], y: &[String]| x.iter().any(|f| y.contains(f));
    hit(&a.main, &b.main) || hit(&a.alt, &b.whole) || hit(&b.alt, &a.whole)
}

pub fn same_title(a: &str, b: &str) -> bool {
    forms_match(&title_forms(a), &title_forms(b))
}

fn separator() -> &'static Regex {
    pattern!(r"(?i)\s*(?:,|、|;|/|&|\+|×| x | feat\.? | ft\.? | with )\s*")
}

fn split_artists(a: &str) -> Vec<String> {
    unique(std::iter::once(a).chain(separator().split(a)).map(clean))
}

pub fn first_artist(a: &str) -> String {
    separator()
        .split(a)
        .next()
        .unwrap_or_default()
        .trim()
        .into()
}

fn same_name(a: &str, b: &str) -> bool {
    if norm(a) == norm(b) {
        return true;
    }
    let (short, long) = if length(a) <= length(b) {
        (a, b)
    } else {
        (b, a)
    };
    // 「米津玄師 Kenshi Yonezu」包含「米津玄師」算同一人；「Avocado」包含「Ado」不算
    if has_cjk(short) {
        return length(short) >= 2 && long.contains(short);
    }
    if length(short) < 4 {
        return false;
    }
    let is_word = |c: Option<char>| {
        c.is_some_and(|c| pattern!(r"[\p{L}\p{N}]").is_match(c.encode_utf8(&mut [0; 4])))
    };
    let mut from = 0;
    while let Some(at) = long[from..].find(short).map(|i| i + from) {
        let end = at + short.len();
        if !is_word(long[..at].chars().next_back()) && !is_word(long[end..].chars().next()) {
            return true;
        }
        from = at + long[at..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// names 要先用 clean 處理過
pub fn artist_in(a: &str, names: &[String]) -> bool {
    split_artists(a)
        .iter()
        .any(|x| names.iter().any(|y| same_name(x, y)))
}

pub fn same_artist(a: &str, b: &str) -> bool {
    artist_in(a, &split_artists(b))
}

/// 一邊是中日韓文、一邊是英文，可能只是寫法不同
pub fn maybe_alias(a: &str, b: &str) -> bool {
    translated(a, b)
}

// ---------- 歌詞內容 ----------
/// 兩份歌詞有多少句相同（0 到 1）；句數太少無法判斷時回傳 None
pub fn overlap(a: &[Line], b: &[Line]) -> Option<f64> {
    let set = |lines: &[Line]| -> HashSet<String> {
        lines
            .iter()
            .map(|l| norm(&l.text))
            .filter(|t| length(t) > 1)
            .collect()
    };
    let (x, y) = (set(a), set(b));
    let least = x.len().min(y.len());
    (least >= 3).then(|| x.intersection(&y).count() as f64 / least as f64)
}

pub fn lines_have_cjk(lines: &[Line]) -> bool {
    lines.iter().any(|l| has_cjk(&l.text))
}
