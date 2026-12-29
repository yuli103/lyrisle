//! 讀取 Spotify 目前的播放狀態。

use lyrics::tracker::Snapshot;
use std::time::{Duration, Instant};

/// 專輯封面。附上歌名和歌手，畫面才能確認是不是目前這首的
#[derive(Clone, Debug, PartialEq)]
pub struct Cover {
    pub title: String,
    pub artist: String,
    /// 圖檔的內容
    pub image: Vec<u8>,
}

/// 換歌後隔多久去讀封面；封面可能比歌名晚到，所以多讀幾次
const COVER_DELAYS: [Duration; 3] = [
    Duration::from_millis(200),
    Duration::from_millis(1200),
    Duration::from_millis(3000),
];

/// 在背景持續監看，狀態改變時呼叫 `on_change`；沒有在播時傳入 None。
/// 讀到新封面時呼叫 `on_cover`
pub fn watch(
    on_change: impl Fn(Option<Snapshot>) + Send + 'static,
    on_cover: impl Fn(Cover) + Send + 'static,
) {
    std::thread::Builder::new()
        .name("media".into())
        .spawn(move || {
            let mut source = platform::Source::default();
            let mut last: Option<Option<Snapshot>> = None;
            let mut changed_at = Instant::now();
            let mut covers_read = COVER_DELAYS.len();
            let mut cover = None;
            loop {
                // 讀取失敗多半是 Spotify 正在啟動或換歌，保留上次的狀態，下一輪再試
                if let Some(now) = source.read() {
                    if last.as_ref() != Some(&now) {
                        if song(last.as_ref().and_then(|s| s.as_ref())) != song(now.as_ref()) {
                            changed_at = Instant::now();
                            covers_read = 0;
                        }
                        on_change(now.clone());
                        last = Some(now);
                    }
                }
                if let (Some(Some(now)), Some(delay)) = (&last, COVER_DELAYS.get(covers_read)) {
                    if changed_at.elapsed() >= *delay {
                        covers_read += 1;
                        let next = source.cover().map(|image| Cover {
                            title: now.title.clone(),
                            artist: now.artist.clone(),
                            image,
                        });
                        if next.is_some() && next != cover {
                            cover = next;
                            cover.clone().into_iter().for_each(&on_cover);
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        })
        .expect("無法建立監看執行緒");
}

fn song(snapshot: Option<&Snapshot>) -> Option<(&str, &str, &str)> {
    snapshot.map(|s| (s.title.as_str(), s.artist.as_str(), s.album.as_str()))
}

mod platform {
    //! Windows 的系統媒體控制（SMTC），也就是音量面板上顯示的那份資訊。

    use super::Snapshot;
    use windows::{
        core::Result,
        Media::Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        Storage::Streams::DataReader,
    };

    #[derive(Default)]
    pub struct Source {
        manager: Option<Manager>,
    }

    impl Source {
        pub fn read(&mut self) -> Option<Option<Snapshot>> {
            match self.try_read() {
                Ok(snapshot) => Some(snapshot),
                Err(_) => {
                    self.manager = None; // 下一輪重新連線
                    None
                }
            }
        }

        /// 目前的封面；沒有或讀不到都回傳 None
        pub fn cover(&mut self) -> Option<Vec<u8>> {
            let session = self.session().ok()??;
            cover_bytes(&session).ok().filter(|b| !b.is_empty())
        }

        fn try_read(&mut self) -> Result<Option<Snapshot>> {
            self.session()?.map(|s| snapshot(&s)).transpose()
        }

        fn session(&mut self) -> Result<Option<Session>> {
            let manager = match &self.manager {
                Some(manager) => manager,
                None => self.manager.insert(Manager::RequestAsync()?.get()?),
            };
            for session in manager.GetSessions()? {
                // 官網版與 Microsoft Store 版的 id 都含有 spotify
                if session
                    .SourceAppUserModelId()?
                    .to_string()
                    .to_lowercase()
                    .contains("spotify")
                {
                    return Ok(Some(session));
                }
            }
            Ok(None)
        }
    }

    fn cover_bytes(session: &Session) -> Result<Vec<u8>> {
        const MAX: u64 = 4 * 1024 * 1024;
        let stream = session
            .TryGetMediaPropertiesAsync()?
            .get()?
            .Thumbnail()?
            .OpenReadAsync()?
            .get()?;
        let size = stream.Size()?.min(MAX) as u32;
        let reader = DataReader::CreateDataReader(&stream)?;
        let mut bytes = vec![0; reader.LoadAsync(size)?.get()? as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    }

    fn snapshot(session: &Session) -> Result<Snapshot> {
        let media = session.TryGetMediaPropertiesAsync()?.get()?;
        let timeline = session.GetTimelineProperties()?;
        let start = timeline.StartTime()?.Duration;
        let mut artist = media.Artist()?.to_string();
        if artist.is_empty() {
            artist = media.AlbumArtist()?.to_string();
        }
        Ok(Snapshot {
            title: media.Title()?.to_string(),
            artist,
            album: media.AlbumTitle()?.to_string(),
            position: seconds(timeline.Position()?.Duration - start),
            duration: seconds(timeline.EndTime()?.Duration - start),
            updated_at: super::unix_millis(timeline.LastUpdatedTime()?.UniversalTime),
            playing: session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
        })
    }

    /// WinRT 的時間長度以 100 奈秒為單位
    fn seconds(ticks: i64) -> f64 {
        ticks as f64 / 1e7
    }
}

/// WinRT 的時刻從 1601 年起算、以 100 奈秒為單位；沒有提供時回傳 0
fn unix_millis(universal_time: i64) -> f64 {
    const EPOCH_GAP_MS: i64 = 11_644_473_600_000;
    let ms = universal_time / 10_000 - EPOCH_GAP_MS;
    if ms > 0 {
        ms as f64
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn converts_winrt_time() {
        // 2020-01-01T00:00:00Z
        assert_eq!(
            super::unix_millis(132_223_104_000_000_000),
            1_577_836_800_000.0
        );
        assert_eq!(super::unix_millis(0), 0.0);
    }
}
