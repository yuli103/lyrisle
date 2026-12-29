//! 合併 LRCLIB 與 AMLL 的結果，排出這首歌可用的版本，第一個是預設。

use crate::{
    lrclib::{has_words, rank},
    matching::overlap,
    wordlyrics::{compare, shift, Fit},
    Line, Version,
};

const MAX_VERSIONS: usize = 8;

/// 內容和時間都一樣的就不必讓人重複挑
fn duplicate(a: &Version, b: &Version) -> bool {
    if a.instrumental || b.instrumental {
        return a.instrumental == b.instrumental;
    }
    let first = |lines: &[Line]| lines.iter().find(|l| !l.text.is_empty()).map(|l| l.time);
    has_words(&a.lines) == has_words(&b.lines)
        && overlap(&a.lines, &b.lines).unwrap_or(0.0) >= 0.9
        && compare(&a.lines, &b.lines) == Fit::Shift(0.0)
        && first(&a.lines)
            .zip(first(&b.lines))
            .is_some_and(|(a, b)| (a - b).abs() < 0.5)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub versions: Vec<Version>,
    /// false 代表沒有夠可信的，versions 只供手動挑選
    pub found: bool,
}

pub fn arrange(entries: &[Version], amll: &[Version]) -> Choices {
    let ranked = rank(entries);
    let best = ranked.versions.first().filter(|_| ranked.best);
    let reference = best.filter(|b| !b.instrumental);
    let align = |v: &Version| {
        let trust = v.sure.then_some(0.0);
        let Some(reference) = reference else {
            return trust;
        };
        match compare(&v.lines, &reference.lines) {
            Fit::Shift(offset) => Some(offset),
            Fit::Unknown => trust,
            // AMLL 有人審核過；LRCLIB 只有一筆孤證又和它不同時，相信 AMLL
            Fit::No => trust.filter(|_| {
                ranked.support < 2
                    && overlap(&v.lines, &reference.lines).is_some_and(|same| same < 0.15)
            }),
        }
    };
    let moved = |v: &Version, offset: f64| Version {
        lines: shift(&v.lines, offset),
        ..v.clone()
    };

    let mut good: Vec<Version> = amll
        .iter()
        .filter_map(|c| align(c).map(|offset| moved(c, offset)))
        .collect();
    if let Some(best) = reference.filter(|b| !has_words(&b.lines)) {
        // 同一份歌詞裡，有逐字而且時間對得上的優先
        good.extend(
            ranked
                .versions
                .iter()
                .skip(1)
                .filter(|v| v.artist == best.artist && has_words(&v.lines) && v.diff <= 2.0)
                .find_map(|v| match compare(&v.lines, &best.lines) {
                    Fit::Shift(offset) => Some(moved(v, offset)),
                    _ => None,
                }),
        );
    }
    good.extend(best.cloned());
    let found = !good.is_empty();

    let mut versions: Vec<Version> = Vec::new();
    for v in good.iter().chain(&ranked.versions).chain(amll) {
        if versions.len() >= MAX_VERSIONS {
            break;
        }
        if !versions.iter().any(|x| x.id == v.id || duplicate(x, v)) {
            versions.push(v.clone());
        }
    }
    Choices { versions, found }
}
