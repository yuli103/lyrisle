//! 從 LRCLIB 找歌詞：收集所有可能的版本，再挑出最可信的一份。

use crate::{lyricsfile, matching::*, own::Own, pattern, Line, Reply, Track, Version, Word};
use serde::Deserialize;
use std::{cmp::Ordering, future::Future};

const API: &str = "https://lrclib.net/api";
/// 長度差超過這個秒數，通常是不同版本
const MAX_DIFF: f64 = 4.0;

/// 增強型 LRC：<00:01.00>逐<00:01.50>字<00:02.00>
fn parse_tagged(raw: &str) -> (String, Option<Vec<Word>>) {
    let tag = pattern!(r"<([0-9]+):([0-9]{1,2}(?:\.[0-9]{1,3})?)>");
    let mut words: Vec<Word> = Vec::new();
    let mut text = String::new();
    let mut time = None;
    let mut from = 0;
    let mut piece = |time: Option<f64>, part: &str, words: &mut Vec<Word>| {
        text.push_str(part);
        if let Some(time) = time {
            if let Some(last) = words.last_mut() {
                last.end = time;
            }
            if !part.is_empty() {
                words.push(Word {
                    time,
                    end: time + 0.5,
                    text: part.into(),
                });
            }
        }
    };
    for c in tag.captures_iter(raw) {
        let all = c.get(0).unwrap();
        piece(time, &raw[from..all.start()], &mut words);
        time = Some(number(&c[1]) * 60.0 + number(&c[2]));
        from = all.end();
    }
    piece(time, &raw[from..], &mut words);
    let text = text.trim().to_string();
    if let Some(last) = words.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    // 標記要涵蓋整句才能用，否則會漏字
    let joined: String = words.iter().map(|w| w.text.as_str()).collect();
    let whole = words.len() > 1 && joined == text;
    (text, whole.then_some(words))
}

fn number(s: &str) -> f64 {
    s.parse().unwrap_or(0.0)
}

pub fn parse_lrc(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut offset = 0.0;
    for row in text.split('\n') {
        let row = row.strip_suffix('\r').unwrap_or(row);
        if let Some(c) = pattern!(r"(?i)^\s*\[offset:\s*([+-]?[0-9]+)\s*\]").captures(row) {
            offset = number(&c[1]) / 1000.0;
            continue;
        }
        let head = pattern!(r"^\s*((?:\[[0-9]+:[0-9]{1,2}(?:[.:][0-9]{1,3})?\]\s*)+)(.*)$");
        let Some(head) = head.captures(row) else {
            continue;
        };
        let (sung, words) = parse_tagged(&head[2]);
        for m in pattern!(r"\[([0-9]+):([0-9]{1,2})(?:[.:]([0-9]{1,3}))?\]").captures_iter(&head[1])
        {
            let part = m
                .get(3)
                .map_or(0.0, |p| number(&format!("0.{}", p.as_str())));
            lines.push(Line {
                time: number(&m[1]) * 60.0 + number(&m[2]) + part,
                text: sung.clone(),
                words: words.clone(),
                ..Default::default()
            });
        }
    }
    // LRC 的 offset 為正值時，代表歌詞要提早出現
    if offset != 0.0 {
        for l in &mut lines {
            l.time = (l.time - offset).max(0.0);
            for w in l.words.iter_mut().flatten() {
                w.time -= offset;
                w.end -= offset;
            }
        }
    }
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    lines
}

pub fn has_words(lines: &[Line]) -> bool {
    lines.iter().any(|l| l.words.is_some())
}

/// LRCLIB 回傳的一筆資料
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub id: i64,
    pub track_name: Option<String>,
    pub artist_name: Option<String>,
    pub duration: Option<f64>,
    pub instrumental: bool,
    pub synced_lyrics: Option<String>,
    pub lyricsfile: Option<String>,
}

fn read_lines(item: &Item) -> Vec<Line> {
    let file = lyricsfile::parse(item.lyricsfile.as_deref().unwrap_or_default());
    // 舊歌詞轉成的 Lyricsfile 不會比 LRC 多出資訊，有逐字或真正的結束時間才用
    let richer = file
        .iter()
        .any(|l| l.words.is_some() || (!l.text.is_empty() && l.end.is_some()));
    let lines = if richer {
        file
    } else {
        parse_lrc(item.synced_lyrics.as_deref().unwrap_or_default())
    };
    if lines.iter().any(|l| !l.text.is_empty()) {
        lines
    } else {
        Vec::new()
    }
}

/// 評估一筆資料和這首歌的關係；歌名不同或長度差太多就回傳 None
pub fn inspect(item: &Item, track: &Track, exact: bool) -> Option<Version> {
    let lines = read_lines(item);
    if lines.is_empty() && !item.instrumental {
        return None;
    }
    let name = item.track_name.as_deref().unwrap_or_default();
    let artist_name = item.artist_name.as_deref().unwrap_or_default();
    let diff = item
        .duration
        .filter(|&d| d != 0.0 && track.duration != 0.0)
        .map(|d| (d - track.duration).abs());
    if !exact {
        if !same_title(&track.title, name) || diff.is_some_and(|d| d > MAX_DIFF) {
            return None;
        }
        // 一邊寫 Live 一邊沒寫：長度幾乎一樣才可能是同一個版本
        if variant(&track.title) != variant(name) && diff.is_none_or(|d| d > 1.5) {
            return None;
        }
    }
    // 英文版配到日文版這類情況不自動採用，但留著讓人手動挑
    let same_language = language(&track.title) == language(name);
    let artist = exact || (same_language && same_artist(&track.artist, artist_name));
    Some(Version {
        id: format!("lrclib:{}", item.id),
        source: "LRCLIB",
        instrumental: lines.is_empty(),
        lines,
        diff: diff.unwrap_or(2.0),
        exact,
        artist,
        alias: !artist
            && same_language
            && maybe_alias(&track.artist, artist_name)
            && diff.is_some_and(|d| d <= 2.0),
        same_name: norm(name) == norm(&track.title),
        sure: false,
    })
}

/// 內容相同的歸成一組：同一首歌多人上傳時，多數人傳的那份比較可信
fn group(pool: Vec<&Version>) -> Vec<Vec<&Version>> {
    let mut groups: Vec<Vec<&Version>> = Vec::new();
    for e in pool {
        let home = groups.iter_mut().find(|g| {
            g[0].instrumental == e.instrumental
                && (e.instrumental || overlap(&g[0].lines, &e.lines).unwrap_or(0.0) >= 0.4)
        });
        match home {
            Some(home) => home.push(e),
            None => groups.push(vec![e]),
        }
    }
    groups
}

fn quality(e: &Version) -> f64 {
    let bonus = |yes: bool, value: f64| if yes { value } else { 0.0 };
    -e.diff + bonus(has_words(&e.lines), 1.0) + bonus(e.exact, 0.5) + bonus(e.same_name, 0.3)
}

fn better(a: &&Version, b: &&Version) -> Ordering {
    quality(b).total_cmp(&quality(a))
}

pub struct Ranked {
    /// 第一份夠不夠可信；不夠的話 versions 只供手動挑選
    pub best: bool,
    /// 有幾筆內容相同的互相佐證
    pub support: usize,
    pub versions: Vec<Version>,
}

pub fn rank(entries: &[Version]) -> Ranked {
    let mut unique: Vec<&Version> = Vec::new();
    for e in entries {
        match unique.iter_mut().find(|x| x.id == e.id) {
            Some(old) => *old = e,
            None => unique.push(e),
        }
    }
    let only = |keep: fn(&Version) -> bool| -> Vec<&Version> {
        unique.iter().copied().filter(|e| keep(e)).collect()
    };
    let trusted = only(|e| e.artist);
    let sure = !trusted.is_empty();
    let pool = if sure { trusted } else { only(|e| e.alias) };

    // 有原文時，不用整首羅馬拼音或翻譯的版本
    let original = pool.iter().any(|e| lines_have_cjk(&e.lines));
    let weight = |g: &[&Version]| {
        let exact = if g.iter().any(|e| e.exact) { 0.5 } else { 0.0 };
        let foreign = original && !lines_have_cjk(&g[0].lines);
        g.len() as f64 + exact - if foreign { 100.0 } else { 0.0 }
    };
    let mut groups = group(pool);
    for g in &mut groups {
        g.sort_by(better);
    }
    groups.sort_by(|a, b| {
        weight(b)
            .total_cmp(&weight(a))
            .then_with(|| better(&a[0], &b[0]))
    });

    // 歌手對不上、只是可能的別名：要有兩筆以上而且內容一致才相信
    let rivals = groups.iter().skip(1).any(|g| weight(g) > 0.0);
    let best = !groups.is_empty() && (sure || (groups[0].len() >= 2 && !rivals));
    let support = if best { groups[0].len() } else { 0 };
    let mut versions: Vec<&Version> = groups.into_iter().flatten().collect();
    unique.sort_by(better);
    for e in unique {
        if !versions.iter().any(|v| v.id == e.id) {
            versions.push(e);
        }
    }
    Ranked {
        best,
        support,
        versions: versions.into_iter().cloned().collect(),
    }
}

async fn request<F>(
    path: &str,
    params: &[(&str, String)],
    get: &impl Fn(String) -> F,
) -> Result<Option<String>, String>
where
    F: Future<Output = Result<Reply, String>>,
{
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params)
        .finish();
    let Reply { status, text } = get(format!("{API}{path}?{query}")).await?;
    match status {
        404 => Ok(None),
        400.. => Err(format!("LRCLIB HTTP {status}")),
        _ => Ok(Some(text)),
    }
}

/// 收集 LRCLIB 上所有可能的版本。精確查詢命中時會先呼叫 on_first
pub async fn collect<F>(
    track: &Track,
    get: impl Fn(String) -> F,
    on_first: impl FnOnce(&Version),
) -> Result<Vec<Version>, String>
where
    F: Future<Output = Result<Reply, String>>,
{
    let title = clean_title(&track.title);
    let artist = first_artist(&track.artist);
    let mut entries: Vec<Version> = Vec::new();

    if !track.artist.is_empty() {
        let mut params = vec![
            ("track_name", track.title.clone()),
            ("artist_name", track.artist.clone()),
        ];
        if !track.album.is_empty() {
            params.push(("album_name", track.album.clone()));
        }
        if track.duration != 0.0 {
            params.push(("duration", (track.duration + 0.5).floor().to_string()));
        }
        if let Some(text) = request("/get", &params, &get).await? {
            let item: Item = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            if let Some(exact) = inspect(&item, track, true) {
                on_first(&exact);
                entries.push(exact);
            }
        }
    }

    // 精確查詢只給一筆，內容可能是別人傳錯的，所以一定再搜尋一次來互相比對
    let mut searches = vec![vec![("track_name", title.clone())]];
    if !artist.is_empty() {
        searches.insert(
            0,
            vec![
                ("track_name", title.clone()),
                ("artist_name", artist.clone()),
            ],
        );
        searches.push(vec![("q", format!("{title} {artist}"))]);
    }
    for params in searches {
        let found = request("/search", &params, &get).await.and_then(|text| {
            let text = text.unwrap_or_else(|| "[]".into());
            serde_json::from_str::<serde_json::Value>(&text).map_err(|e| e.to_string())
        });
        let items = match found {
            Ok(items) => items,
            Err(e) if entries.is_empty() => return Err(e),
            Err(_) => break,
        };
        for item in items.as_array().into_iter().flatten() {
            // 一筆格式不對不影響其他筆
            let Ok(item) = Item::deserialize(item) else {
                continue;
            };
            if let Some(e) = inspect(&item, track, false) {
                if !entries.iter().any(|x| x.id == e.id) {
                    entries.push(e);
                }
            }
        }
        if rank(&entries).best {
            break;
        }
    }
    Ok(entries)
}

/// 手動搜尋最多列出幾份
const MAX_FOUND: usize = 20;

/// 手動搜尋找到的一份
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub own: Own,
    pub title: String,
    pub artist: String,
    /// 秒；沒有寫的話是 0
    pub duration: f64,
}

/// 照使用者打的字搜尋。由人來判斷是不是同一首，所以不比對歌名和歌手，
/// 只把長度接近 duration 的排在前面
pub async fn find<F>(
    title: &str,
    artist: &str,
    duration: f64,
    get: impl Fn(String) -> F,
) -> Result<Vec<Found>, String>
where
    F: Future<Output = Result<Reply, String>>,
{
    let (title, artist) = (title.trim(), artist.trim());
    let all = format!("{title} {artist}").trim().to_string();
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let mut searches = vec![vec![("q", all)]];
    if !title.is_empty() {
        let mut fields = vec![("track_name", title.to_string())];
        if !artist.is_empty() {
            fields.push(("artist_name", artist.to_string()));
        }
        searches.insert(0, fields);
    }
    let mut found: Vec<Found> = Vec::new();
    for params in searches {
        let items = request("/search", &params, &get).await.and_then(|text| {
            serde_json::from_str::<Vec<serde_json::Value>>(text.as_deref().unwrap_or("[]"))
                .map_err(|e| e.to_string())
        });
        let items = match items {
            Ok(items) => items,
            Err(e) if found.is_empty() => return Err(e),
            Err(_) => break,
        };
        for item in items.iter().filter_map(|i| Item::deserialize(i).ok()) {
            let id = format!("lrclib:{}", item.id);
            let lines = read_lines(&item);
            if lines.is_empty() || found.iter().any(|f| f.own.id == id) {
                continue;
            }
            found.push(Found {
                own: Own {
                    id,
                    imported: false,
                    lines,
                },
                title: item.track_name.unwrap_or_default(),
                artist: item.artist_name.unwrap_or_default(),
                duration: item.duration.unwrap_or_default(),
            });
        }
        if found.len() >= 5 {
            break;
        }
    }
    let far = |f: &Found| match (f.duration - duration).abs() {
        _ if duration == 0.0 => 0,
        d if d <= 2.0 => 0,
        d if d <= MAX_DIFF => 1,
        _ => 2,
    };
    found.sort_by_key(far);
    found.truncate(MAX_FOUND);
    Ok(found)
}
