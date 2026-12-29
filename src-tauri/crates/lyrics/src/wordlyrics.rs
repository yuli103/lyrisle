//! 從 AMLL TTML DB（CC0，約 3500 首）找逐字歌詞。
//! 索引裡沒有歌曲長度，所以會拿 LRCLIB 的逐句時間交叉核對，避免用到不同版本。

use crate::{length, matching::*, pattern, timing::has_kana, ttml, Line, Reply, Track, Version};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs,
    future::Future,
    path::PathBuf,
    time::{Duration, SystemTime},
};

const BASE: &str = "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/main";
const REFRESH: Duration = Duration::from_secs(3 * 24 * 60 * 60);
const RETRY: Duration = Duration::from_secs(60 * 60);

pub struct Entry {
    file: String,
    titles: Vec<Forms>,
    variants: Vec<String>,
    artists: Vec<String>,
    albums: Vec<String>,
}

fn kind(title: &str) -> String {
    variant(title) + &language(title)
}

fn parse_row(row: &str) -> Option<Entry> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Row {
        metadata: Vec<(String, Vec<String>)>,
        raw_lyric_file: String,
    }
    let row: Row = serde_json::from_str(row).ok()?; // 壞掉的一行不影響其他歌
    if !pattern!(r"^[A-Za-z0-9_.-]+\.ttml$").is_match(&row.raw_lyric_file) {
        return None;
    }
    let meta: HashMap<String, Vec<String>> = row.metadata.into_iter().collect();
    let read = |key: &str| meta.get(key).map_or(&[][..], |v| v);
    let titles = read("musicName");
    Some(Entry {
        file: row.raw_lyric_file,
        titles: titles.iter().map(|t| title_forms(t)).collect(),
        variants: titles.iter().map(|t| kind(t)).collect(),
        artists: read("artists").iter().map(|a| clean(a)).collect(),
        albums: read("album").iter().map(|a| norm(a)).collect(),
    })
}

pub fn parse_index(text: &str) -> Vec<Entry> {
    text.lines().filter_map(parse_row).collect()
}

#[derive(Debug, PartialEq)]
pub struct Found {
    pub file: String,
    /// 歌手對不上不直接淘汰（可能只是羅馬字寫法），但要通過時間核對才用
    pub sure: bool,
    pub album: bool,
}

pub fn find_entries(entries: &[Entry], track: &Track) -> Vec<Found> {
    let wanted = title_forms(&track.title);
    let kind = kind(&track.title);
    let album = norm(&track.album);
    let mut found: Vec<Found> = entries
        .iter()
        .filter(|e| e.titles.iter().any(|t| forms_match(&wanted, t)) && e.variants.contains(&kind))
        .map(|e| Found {
            file: e.file.clone(),
            sure: artist_in(&track.artist, &e.artists),
            album: !album.is_empty() && e.albums.contains(&album),
        })
        .collect();
    found.sort_by(|a, b| {
        (b.sure, b.album)
            .cmp(&(a.sure, a.album))
            .then_with(|| b.file.cmp(&a.file))
    });
    found.truncate(3);
    found
}

/// 和逐句歌詞比對的結果
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// 對得上，要平移這麼多秒
    Shift(f64),
    /// 不同版本，或不同的歌
    No,
    /// 資料不夠，無法判斷
    Unknown,
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

pub fn compare(words: &[Line], reference: &[Line]) -> Fit {
    // 重複出現的句子不知道該對哪一次，所以不用
    let once = |lines: &[Line]| {
        let mut seen: HashMap<String, Option<f64>> = HashMap::new();
        for l in lines {
            let key = norm(&l.text);
            if length(&key) > 2 {
                seen.entry(key)
                    .and_modify(|t| *t = None)
                    .or_insert(Some(l.time));
            }
        }
        seen
    };
    let (a, b) = (once(words), once(reference));
    let diffs: Vec<f64> = a
        .iter()
        .filter_map(|(k, t)| Some((*b.get(k)?)? - (*t)?))
        .collect();
    if diffs.len() < 4 {
        // 用同一種文字寫、內容卻幾乎沒有重複，就是不同的歌
        let any = |lines: &[Line], test: fn(&str) -> bool| lines.iter().any(|l| test(&l.text));
        let same_script = any(words, has_kana) == any(reference, has_kana)
            && any(words, has_cjk) == any(reference, has_cjk);
        let different = overlap(words, reference).is_some_and(|s| s < 0.15) && same_script;
        return if different { Fit::No } else { Fit::Unknown };
    }
    let mid = median(diffs.clone());
    let spread = median(diffs.iter().map(|d| (d - mid).abs()).collect());
    if spread > 1.0 || mid.abs() > 15.0 {
        return Fit::No;
    }
    Fit::Shift(if mid.abs() > 0.8 { mid } else { 0.0 }) // 小誤差以逐字版為準
}

pub fn shift(lines: &[Line], s: f64) -> Vec<Line> {
    let mut lines = lines.to_vec();
    if s != 0.0 {
        for l in &mut lines {
            l.time += s;
            l.end = l.end.map(|end| end + s);
            for w in l.words.iter_mut().flatten() {
                w.time += s;
                w.end += s;
            }
        }
    }
    lines
}

pub struct WordLyrics {
    cache: PathBuf,
    entries: Vec<Entry>,
    /// 什麼時候要重新下載；None 代表還沒載入
    until: Option<SystemTime>,
}

impl WordLyrics {
    pub fn new(cache: PathBuf) -> Self {
        Self {
            cache,
            entries: Vec::new(),
            until: None,
        }
    }

    /// 先把索引準備好，第一首歌就不用等
    pub async fn load<F>(&mut self, get: &impl Fn(String) -> F) -> Result<(), String>
    where
        F: Future<Output = Result<Reply, String>>,
    {
        let now = SystemTime::now();
        if self.until.is_some_and(|until| now < until) {
            return Ok(());
        }
        let saved_at = fs::metadata(&self.cache).and_then(|m| m.modified()).ok();
        let cached = saved_at.zip(fs::read_to_string(&self.cache).ok());
        if let Some((saved_at, text)) = &cached {
            if now < *saved_at + REFRESH {
                self.entries = parse_index(text);
                self.until = Some(*saved_at + REFRESH);
                return Ok(());
            }
        }
        match download("/metadata/raw-lyrics-index.jsonl", get).await {
            Ok(text) => {
                // 存不了只是下次要重新下載。先寫到旁邊再換，中途關掉也不會留下半個檔案
                let part = self.cache.with_extension("tmp");
                let _ = fs::write(&part, &text).and_then(|_| fs::rename(&part, &self.cache));
                self.entries = parse_index(&text);
                self.until = Some(now + REFRESH);
            }
            Err(e) => {
                let Some((_, text)) = cached else {
                    return Err(e);
                };
                self.entries = parse_index(&text); // 先用舊的，一小時後再試
                self.until = Some(now + RETRY);
            }
        }
        Ok(())
    }

    /// 候選歌詞，還沒核對時間
    pub async fn candidates<F>(
        &mut self,
        track: &Track,
        get: impl Fn(String) -> F,
    ) -> Result<Vec<Version>, String>
    where
        F: Future<Output = Result<Reply, String>>,
    {
        self.load(&get).await?;
        let mut out = Vec::new();
        for c in find_entries(&self.entries, track) {
            let lines = ttml::parse(&download(&format!("/raw-lyrics/{}", c.file), &get).await?);
            // 比這首歌還長就是版本不同
            let longer = |l: &Line| track.duration != 0.0 && l.time > track.duration + 1.0;
            if !lines.iter().any(|l| l.words.is_some()) || lines.last().is_some_and(longer) {
                continue;
            }
            out.push(amll(&c.file, c.sure, lines));
        }
        Ok(out)
    }
}

#[doc(hidden)]
pub fn amll(file: &str, sure: bool, lines: Vec<Line>) -> Version {
    Version {
        id: format!("amll:{file}"),
        source: "AMLL",
        lines,
        instrumental: false,
        diff: 0.0,
        exact: false,
        artist: false,
        alias: false,
        same_name: false,
        sure,
    }
}

async fn download<F>(path: &str, get: &impl Fn(String) -> F) -> Result<String, String>
where
    F: Future<Output = Result<Reply, String>>,
{
    let Reply { status, text } = get(format!("{BASE}{path}")).await?;
    if status >= 400 {
        return Err(format!("AMLL HTTP {status}"));
    }
    Ok(text)
}
