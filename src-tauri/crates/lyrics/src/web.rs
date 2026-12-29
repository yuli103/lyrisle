//! 整理瀏覽器給的歌名與歌手。
//!
//! YouTube Music 的歌曲名稱通常很乾淨，但音樂影片用的是影片標題，
//! 例如「歌手 - 歌名 (Official Music Video)」，不整理就查不到歌詞。

use crate::{
    matching::{same_artist, variant},
    pattern,
};

/// 回傳整理後的（歌名, 歌手）；整理完變成空的就保留原樣
pub fn tidy(title: &str, artist: &str) -> (String, String) {
    let artist = pattern!(r"\s+-\s+Topic$").replace(artist.trim(), "");
    let mut name = title.trim().to_string();
    for step in [without_notes, without_tail] {
        name = keep(step(&name), name);
    }
    name = keep(without_artist(&name, &artist), name);
    (name, artist.into())
}

fn keep(next: String, old: String) -> String {
    let next = next.trim();
    if next.is_empty() {
        old
    } else {
        next.into()
    }
}

/// 去掉「(Official Video)」這類括號；現場、混音等版本的標示要留著，才不會配到原版
fn without_notes(title: &str) -> String {
    pattern!(r"\s*[(\[【（]([^)\]】）]*)[)\]】）]")
        .replace_all(title, |c: &regex::Captures| {
            let promo = pattern!(
                r"(?i)\bofficial\b|\bmusic video\b|\blyrics?( video)?$|^audio$|\bm/?v\b|\bvisuali[sz]er\b|^(hd|hq|4k)$|官方|公式|歌詞|歌词|高畫質|高清"
            );
            let version = variant(&format!("x ({})", &c[1])).contains('1');
            if promo.is_match(&c[1]) && !version {
                String::new()
            } else {
                c[0].to_string()
            }
        })
        .into_owned()
}

/// 去掉沒有括號的「Official Music Video」「MV」
fn without_tail(title: &str) -> String {
    pattern!(
        r"(?i)(\s*[-–|｜/]\s*|\s+|([」』]))(official\s+(music\s+|lyrics?\s+)?(video|audio|mv|m/v)|music\s+video|mv|m/v|官方\s*mv)$"
    )
    .replace(title, "$2")
    .into_owned()
}

/// 「歌手 - 歌名」「歌名 - 歌手」「歌手「歌名」」只留歌名
fn without_artist(title: &str, artist: &str) -> String {
    if let Some(c) = pattern!(r"^(.+?)\s+[-–—]\s+(.+)$").captures(title) {
        if same_artist(&c[1], artist) {
            return c[2].into();
        }
        if same_artist(&c[2], artist) {
            return c[1].into();
        }
    }
    if let Some(c) = pattern!(r"^(.+?)\s*[「『](.+)[」』]$").captures(title) {
        if same_artist(&c[1], artist) {
            return c[2].into();
        }
    }
    title.into()
}
