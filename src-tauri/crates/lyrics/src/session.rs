//! 目前這首歌的歌詞：什麼時候查、用哪一份、使用者換過什麼。
//!
//! 這裡只決定要做什麼，不連網也不計時。呼叫端照 Lookup 指定的時間等待後呼叫 begin，
//! 查完再呼叫 finish；過期的查詢會自動忽略。

use crate::{
    chinese::localize,
    own::Own,
    search::{arrange, Choices},
    timing::{finish, Timing},
    tracker, Line, Track, Version,
};
use std::{collections::HashMap, time::Duration};

const RETRY: Duration = Duration::from_secs(15);
const HIDDEN: &str = "hidden";
const CACHE_SIZE: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Status {
    /// 沒有在播
    #[default]
    Idle,
    Loading,
    Ok,
    Instrumental,
    /// 使用者選了不顯示
    Hidden,
    /// 有幾份可能的，但都不夠可信
    Unsure,
    Missing,
    /// 連不上
    Error,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics {
    pub status: Status,
    pub lines: Vec<Line>,
    pub timing: Timing,
    pub source: Option<&'static str>,
    /// 是哪一份歌詞
    pub id: String,
    /// 第幾份；None 代表沒有選
    pub index: Option<usize>,
    pub count: usize,
}

/// 要做的一次查詢
#[derive(Clone, Debug, PartialEq)]
pub struct Lookup {
    id: u64,
    pub track: Track,
    pub after: Duration,
    force: bool,
}

#[derive(Default)]
pub struct Session {
    pub lyrics: Lyrics,
    /// 歌曲 → 選過的版本
    pub choices: HashMap<String, String>,
    /// 歌曲 → 使用者自己指定的歌詞，排在第一份
    pub own: HashMap<String, Own>,
    cache: Vec<(String, Choices)>,
    track: Option<Track>,
    scheduled: String,
    id: u64,
}

fn cache_key(track: &Track) -> String {
    format!("{}|{}", tracker::key(track), track.duration.round())
}

fn empty(status: Status) -> Lyrics {
    Lyrics {
        status,
        ..Default::default()
    }
}

fn present(version: &Version, duration: f64) -> Lyrics {
    let source = Some(version.source);
    if version.instrumental {
        return Lyrics {
            source,
            ..empty(Status::Instrumental)
        };
    }
    let (lines, timing) = finish(&localize(version.lines.clone()), duration);
    Lyrics {
        lines,
        timing,
        id: version.id.clone(),
        source,
        ..empty(Status::Ok)
    }
}

impl Session {
    pub fn new(choices: HashMap<String, String>) -> Self {
        Self {
            choices,
            ..Default::default()
        }
    }

    /// 播放狀態改變時呼叫；需要查詢時回傳 Lookup
    pub fn follow(&mut self, track: Option<&Track>) -> Option<Lookup> {
        let Some(track) = track else {
            self.track = None;
            self.scheduled.clear();
            self.id += 1;
            self.lyrics = empty(Status::Idle);
            return None;
        };
        let changed = self.track.as_ref().map(tracker::key) != Some(tracker::key(track));
        self.track = Some(track.clone());
        if changed {
            self.id += 1; // 讓上一首還沒回來的結果作廢
            self.wait(track);
        }
        let key = cache_key(track);
        if key == self.scheduled {
            return None;
        }
        self.scheduled = key;
        // 歌曲長度常比歌名晚到，等它一下；連續切歌時也不會每首都送出請求
        let after = if track.duration > 0.0 { 350 } else { 2500 };
        Some(self.lookup(Duration::from_millis(after), false))
    }

    fn lookup(&mut self, after: Duration, force: bool) -> Lookup {
        self.id += 1;
        Lookup {
            id: self.id,
            track: self.track.clone().unwrap_or_default(),
            after,
            force,
        }
    }

    /// 等待時間到了；回傳 true 才要真的連網查詢
    pub fn begin(&mut self, lookup: &Lookup) -> bool {
        if lookup.id != self.id {
            return false;
        }
        if !lookup.force && self.cached(&lookup.track).is_some() {
            self.show(&lookup.track);
            return false;
        }
        self.wait(&lookup.track);
        true
    }

    /// 精確查詢命中就先顯示，等全部到齊比對過再決定用哪一份
    pub fn preview(&mut self, lookup: &Lookup, version: &Version) {
        let track = &lookup.track;
        let key = tracker::key(track);
        if lookup.id == self.id && !self.choices.contains_key(&key) && !self.own.contains_key(&key)
        {
            self.lyrics = present(version, track.duration);
        }
    }

    /// 查完了；LRCLIB 連不上時回傳下一次重試
    pub fn finish(
        &mut self,
        lookup: &Lookup,
        lrclib: Result<Vec<Version>, String>,
        amll: Vec<Version>,
    ) -> Option<Lookup> {
        if lookup.id != self.id {
            return None;
        }
        let key = cache_key(&lookup.track);
        let Ok(entries) = lrclib else {
            let own = self.own.contains_key(&tracker::key(&lookup.track));
            if own || amll.iter().any(|v| v.sure) {
                // 先用 AMLL 的，連上後會再核對
                self.display(&lookup.track, &arrange(&[], &amll));
            } else {
                self.lyrics = empty(Status::Error);
            }
            return Some(self.lookup(RETRY, true));
        };
        self.cache.retain(|(k, _)| *k != key);
        self.cache.push((key, arrange(&entries, &amll)));
        if self.cache.len() > CACHE_SIZE {
            self.cache.remove(0);
        }
        self.show(&lookup.track);
        None
    }

    fn cached(&self, track: &Track) -> Option<&Choices> {
        let key = cache_key(track);
        self.cache.iter().find(|(k, _)| *k == key).map(|(_, c)| c)
    }

    /// 還在查的時候：自己指定的歌詞不用等，除非這首歌後來選了別份
    fn wait(&mut self, track: &Track) {
        let key = tracker::key(track);
        let own = self.own.get(&key).is_some_and(|own| {
            let chosen = self.choices.get(&key);
            chosen.is_none_or(|id| *id == own.id || id == HIDDEN)
        });
        match own {
            true => self.show(track),
            false => self.lyrics = empty(Status::Loading),
        }
    }

    fn show(&mut self, track: &Track) {
        let choices = self.cached(track).cloned().unwrap_or_default();
        self.display(track, &choices);
    }

    /// 查到的加上自己指定的
    fn versions(&self, track: &Track, choices: &Choices) -> Choices {
        let Some(own) = self.own.get(&tracker::key(track)) else {
            return choices.clone();
        };
        let others = choices.versions.iter().filter(|v| v.id != own.id);
        Choices {
            versions: std::iter::once(own.version())
                .chain(others.cloned())
                .collect(),
            found: true,
        }
    }

    /// 指定某首歌的歌詞，None 是改回自動；那首歌正在播的話馬上換。
    /// 選擇會改變，要存檔；回傳需要的查詢
    pub fn set_own(&mut self, key: &str, own: Option<Own>) -> Option<Lookup> {
        self.choices.remove(key);
        match own {
            Some(own) => self.own.insert(key.into(), own),
            None => self.own.remove(key),
        };
        let track = self.track.clone().filter(|t| tracker::key(t) == key)?;
        if self.own.contains_key(key) || self.cached(&track).is_some() {
            self.show(&track);
            return None;
        }
        Some(self.lookup(Duration::ZERO, true))
    }

    /// 依照記住的選擇，或預設的第一份來顯示
    fn display(&mut self, track: &Track, choices: &Choices) {
        let Choices { versions, found } = self.versions(track, choices);
        let chosen = self.choices.get(&tracker::key(track));
        let count = versions.len();
        let index = match chosen {
            Some(id) if id == HIDDEN => {
                self.lyrics = Lyrics {
                    index: Some(count),
                    count,
                    ..empty(Status::Hidden)
                };
                return;
            }
            Some(id) => versions.iter().position(|v| v.id == *id),
            None => None,
        };
        let index = index.or(found.then_some(0));
        let lyrics = match index {
            Some(i) => present(&versions[i], track.duration),
            None if count > 0 => empty(Status::Unsure),
            None => empty(Status::Missing),
        };
        self.lyrics = Lyrics {
            index,
            count,
            ..lyrics
        };
    }

    /// 換下一份；全部輪過一遍後是「不顯示」，再按回到預設。回傳選擇有沒有變，要存檔
    pub fn next_version(&mut self) -> bool {
        let Some(track) = self.track.clone() else {
            return false;
        };
        let key = tracker::key(&track);
        let cached = self.cached(&track);
        if cached.is_none() && !self.own.contains_key(&key) {
            return false;
        }
        let Choices { versions, .. } = self.versions(&track, &cached.cloned().unwrap_or_default());
        let next = self.lyrics.index.map_or(0, |i| i + 1);
        let chosen = match next.cmp(&versions.len()) {
            std::cmp::Ordering::Less => Some(versions[next].id.clone()),
            std::cmp::Ordering::Equal => Some(HIDDEN.into()),
            std::cmp::Ordering::Greater => None,
        };
        match chosen {
            Some(id) => self.choices.insert(key, id),
            None => self.choices.remove(&key),
        };
        self.show(&track);
        true
    }

    /// 忘記這首歌的選擇並重新查詢；選擇會改變，要存檔
    pub fn reload(&mut self) -> Option<Lookup> {
        let key = tracker::key(self.track.as_ref()?);
        self.choices.remove(&key);
        Some(self.lookup(Duration::ZERO, true))
    }
}
