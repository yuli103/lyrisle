//! 把系統回報的快照整理成「現在放哪首、放到第幾秒」。
//!
//! 系統給的是「在 updated_at 那一刻，進度是 position」，中間要自己用時鐘推算。
//! 暫停後再播放時 updated_at 不一定會更新，所以播放狀態改變時要另外記錄。
//! 時刻的單位都是 Unix 毫秒。

use crate::Track;

/// 換歌時，早於這段時間的進度視為上一首的
const STALE_MS: f64 = 1500.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub position: f64,
    pub duration: f64,
    pub updated_at: f64,
    pub playing: bool,
}

type Time = (f64, f64, f64);

#[derive(Clone, Debug, Default)]
pub struct Tracker {
    /// 目前這首；duration 可能比歌名晚到，還不知道時是 0
    pub track: Option<Track>,
    pub playing: bool,
    position: f64,
    at: f64,
    last: Option<Time>,
    /// 上一首留下的進度快照
    stale: Option<Time>,
}

impl Tracker {
    pub fn key(&self) -> String {
        self.track.as_ref().map(key).unwrap_or_default()
    }

    pub fn duration(&self) -> f64 {
        self.track.as_ref().map_or(0.0, |t| t.duration)
    }

    pub fn position_at(&self, now: f64) -> f64 {
        let p = if self.playing {
            self.position + (now - self.at) / 1000.0
        } else {
            self.position
        };
        match self.duration() {
            0.0 => p,
            duration => p.min(duration),
        }
    }

    /// 沒有在播時 snap 是 None
    pub fn update(&mut self, snap: Option<&Snapshot>, now: f64) {
        let Some(snap) = snap else {
            *self = Self::default();
            return;
        };
        if snap.title.is_empty() {
            return;
        }
        let time = (snap.position, snap.updated_at, snap.duration);
        // 少數情況沒有更新時間，或時間在未來，就當作現在
        let measured = if snap.updated_at > 0.0 && snap.updated_at <= now {
            snap.updated_at
        } else {
            now
        };

        // 先用舊狀態推算到現在，再套用新的播放狀態
        self.position = self.position_at(now);
        self.at = now;
        self.playing = snap.playing;
        let track = Track {
            title: snap.title.clone(),
            artist: snap.artist.clone(),
            album: snap.album.clone(),
            duration: self.duration(),
        };
        let first = self.track.is_none();
        let changed = self.track.as_ref().map(key) != Some(key(&track));
        let track = self.track.insert(track);

        if changed {
            self.stale = None;
            if !first && self.last == Some(time) && now - measured > STALE_MS {
                // 歌名換了但進度還是上一首的：先從頭開始，等新的進度
                self.stale = Some(time);
                self.position = 0.0;
                track.duration = 0.0;
            }
        }
        if Some(time) != self.stale && (Some(time) != self.last || changed) {
            self.stale = None;
            self.position = snap.position;
            self.at = if snap.playing { measured } else { now };
            track.duration = snap.duration;
        }
        self.last = Some(time);
    }

    #[doc(hidden)]
    pub fn raw(&self) -> (f64, f64) {
        (self.position, self.at)
    }
}

/// 記住「換歌詞」的選擇時用的名稱，格式不能改，否則以前選過的都會失效
pub fn key(track: &Track) -> String {
    format!("{}\n{}\n{}", track.title, track.artist, track.album)
}
