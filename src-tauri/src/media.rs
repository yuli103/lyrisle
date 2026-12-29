//! 讀取 Spotify 與瀏覽器裡 YouTube Music 目前的播放狀態。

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

/// 換歌後隔多久去讀封面；封面可能比歌名晚到，網頁的又更慢，所以多讀幾次
const COVER_DELAYS: [Duration; 4] = [
    Duration::from_millis(200),
    Duration::from_millis(1200),
    Duration::from_millis(3000),
    Duration::from_millis(8000),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum App {
    Spotify,
    /// 安裝成應用程式的 YouTube Music，一定是音樂
    YouTubeMusic,
    /// 瀏覽器只說是自己在播，不說是哪個網站
    Browser,
}

impl App {
    fn of(id: &str) -> Option<Self> {
        let id = id.to_lowercase();
        let has = |part: &str| id.contains(part);
        // 官網版與 Microsoft Store 版的 id 都含有 spotify
        if has("spotify") {
            Some(Self::Spotify)
        // Chrome 用固定的代號，太長時中間會被截掉；Edge 用網址
        } else if has("_crx_cinhimbn") || has("music.youtube.com") {
            Some(Self::YouTubeMusic)
        // 其他安裝成應用程式的網站不算
        } else if (has("chrome") || has("msedge")) && !has("_crx_") {
            Some(Self::Browser)
        } else {
            None
        }
    }
}

/// 某個程式正在播的內容
struct Playing {
    id: String,
    app: App,
    snapshot: Snapshot,
}

/// 封面看起來像不像專輯。瀏覽器裡只能這樣分辨：
/// YouTube Music 的歌是正方形封面，一般影片是橫的；沒有封面時瀏覽器會放自己的標誌，角落是透明的
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    width: u32,
    height: u32,
    clear_corner: bool,
}

impl Shape {
    fn is_album(self) -> bool {
        let (w, h) = (self.width as f32, self.height as f32);
        w > 0.0 && (w - h).abs() <= w * 0.03 && !self.clear_corner
    }
}

/// 網頁沒有提供歌手時，瀏覽器會填網址
fn from_a_song_page(s: &Snapshot) -> bool {
    let artist = s.artist.trim().to_lowercase();
    let site = !artist.contains(' ')
        && artist.rsplit_once('.').is_some_and(|(_, end)| {
            [
                "com", "net", "org", "tv", "io", "app", "jp", "tw", "hk", "cn", "kr",
            ]
            .contains(&end)
        });
    !s.title.is_empty() && !artist.is_empty() && !site
}

struct Player {
    now: Playing,
    changed_at: Instant,
    covers_read: usize,
    cover: Option<Cover>,
    /// 封面看起來是音樂。換歌時先沿用上一首的判斷，等新封面到了再決定
    album: bool,
}

impl Player {
    fn new(now: Playing) -> Self {
        Self {
            now,
            changed_at: Instant::now(),
            covers_read: 0,
            cover: None,
            album: false,
        }
    }

    fn update(&mut self, now: Playing) {
        if song(&self.now.snapshot) != song(&now.snapshot) {
            self.changed_at = Instant::now();
            self.covers_read = 0;
            self.cover = None;
        }
        self.now = now;
    }

    fn is_music(&self) -> bool {
        match self.now.app {
            App::Spotify | App::YouTubeMusic => true,
            App::Browser => self.album && from_a_song_page(&self.now.snapshot),
        }
    }

    /// 該讀封面了嗎；讀了就算一次
    fn cover_due(&mut self) -> bool {
        let due = COVER_DELAYS
            .get(self.covers_read)
            .is_some_and(|delay| self.changed_at.elapsed() >= *delay);
        self.covers_read += due as usize;
        due
    }

    fn saw(&mut self, image: Vec<u8>, shape: Option<Shape>) {
        if let Some(shape) = shape {
            self.album = shape.is_album();
        }
        self.cover = Some(Cover {
            title: self.now.snapshot.title.clone(),
            artist: self.now.snapshot.artist.clone(),
            image,
        });
    }
}

/// 同時開著好幾個程式時要跟哪一個：正在播的優先，都在播或都暫停就維持原本的，再來是 Spotify
fn choose<'a>(players: &'a [Player], current: Option<&str>) -> Option<&'a Player> {
    players.iter().filter(|p| p.is_music()).max_by_key(|p| {
        (
            p.now.snapshot.playing,
            current == Some(p.now.id.as_str()),
            p.now.app == App::Spotify,
        )
    })
}

/// 在背景持續監看，狀態改變時呼叫 `on_change`；沒有在播時傳入 None。
/// 讀到新封面時呼叫 `on_cover`
pub fn watch(
    on_change: impl Fn(Option<Snapshot>) + Send + 'static,
    on_cover: impl Fn(Cover) + Send + 'static,
) {
    std::thread::Builder::new()
        .name("media".into())
        .spawn(move || {
            platform::prepare();
            let mut source = platform::Source::default();
            let mut players: Vec<Player> = Vec::new();
            let mut current: Option<String> = None;
            let mut last: Option<Option<Snapshot>> = None;
            let mut cover = None;
            loop {
                // 讀取失敗多半是程式正在啟動或換歌，保留上次的狀態，下一輪再試
                if let Some(found) = source.read() {
                    follow(&mut players, found);
                    for player in &mut players {
                        if player.cover_due() {
                            if let Some(image) = source.cover(&player.now.id) {
                                let shape = platform::shape(&image);
                                player.saw(image, shape);
                            }
                        }
                    }
                    let chosen = choose(&players, current.as_deref());
                    current = chosen.map(|p| p.now.id.clone());
                    let now = chosen.map(|p| p.now.snapshot.clone());
                    if last.as_ref() != Some(&now) {
                        on_change(now.clone());
                        last = Some(now);
                    }
                    let next = chosen.and_then(|p| p.cover.as_ref());
                    if next.is_some() && next != cover.as_ref() {
                        cover = next.cloned();
                        cover.clone().into_iter().for_each(&on_cover);
                    }
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        })
        .expect("無法建立監看執行緒");
}

/// 記得每個程式的封面讀到哪了；關掉的就忘記
fn follow(players: &mut Vec<Player>, found: Vec<Playing>) {
    players.retain(|p| found.iter().any(|f| f.id == p.now.id));
    for now in found {
        match players.iter_mut().find(|p| p.now.id == now.id) {
            Some(player) => player.update(now),
            None => players.push(Player::new(now)),
        }
    }
}

fn song(s: &Snapshot) -> (&str, &str, &str) {
    (&s.title, &s.artist, &s.album)
}

mod platform {
    //! Windows 的系統媒體控制（SMTC），也就是音量面板上顯示的那份資訊。

    use super::{App, Playing, Shape, Snapshot};
    use windows::{
        core::Result,
        Media::Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        Storage::Streams::DataReader,
        Win32::{
            Graphics::Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
                WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom,
                WICDecodeMetadataCacheOnDemand, WICRect,
            },
            System::Com::{
                CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
            },
        },
    };

    #[derive(Default)]
    pub struct Source {
        manager: Option<Manager>,
    }

    impl Source {
        /// 認得的程式目前各在播什麼；讀取失敗時是 None
        pub fn read(&mut self) -> Option<Vec<Playing>> {
            let found = self.sessions().and_then(|sessions| {
                sessions
                    .into_iter()
                    .map(|(id, app, session)| {
                        let snapshot = snapshot(&session, app)?;
                        Ok(Playing { id, app, snapshot })
                    })
                    .collect::<Result<Vec<_>>>()
            });
            if found.is_err() {
                self.manager = None; // 下一輪重新連線
            }
            found.ok()
        }

        /// 目前的封面；沒有或讀不到都回傳 None
        pub fn cover(&mut self, id: &str) -> Option<Vec<u8>> {
            let mut sessions = self.sessions().ok()?.into_iter();
            let (_, _, session) = sessions.find(|s| s.0 == id)?;
            cover_bytes(&session).ok().filter(|b| !b.is_empty())
        }

        #[cfg(test)]
        pub fn ids(&mut self) -> Vec<String> {
            let manager = Manager::RequestAsync().and_then(|m| m.get()).unwrap();
            let sessions = manager.GetSessions().unwrap().into_iter();
            sessions
                .map(|s| s.SourceAppUserModelId().unwrap().to_string())
                .collect()
        }

        /// 同一個程式有好幾個時只看第一個
        fn sessions(&mut self) -> Result<Vec<(String, App, Session)>> {
            let manager = match &self.manager {
                Some(manager) => manager,
                None => self.manager.insert(Manager::RequestAsync()?.get()?),
            };
            let mut found: Vec<(String, App, Session)> = Vec::new();
            for session in manager.GetSessions()? {
                let id = session.SourceAppUserModelId()?.to_string();
                if let Some(app) = App::of(&id) {
                    if !found.iter().any(|f| f.0 == id) {
                        found.push((id, app, session));
                    }
                }
            }
            Ok(found)
        }
    }

    /// 讀圖片大小之前，這個執行緒要先準備好 COM
    pub fn prepare() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    }

    /// 圖片的大小，和左上角是不是透明的
    pub fn shape(image: &[u8]) -> Option<Shape> {
        let read = || -> Result<Shape> {
            unsafe {
                let wic: IWICImagingFactory =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                let stream = wic.CreateStream()?;
                stream.InitializeFromMemory(image)?;
                let decoder = wic.CreateDecoderFromStream(
                    &stream,
                    std::ptr::null(),
                    WICDecodeMetadataCacheOnDemand,
                )?;
                let frame = decoder.GetFrame(0)?;
                let (mut width, mut height) = (0, 0);
                frame.GetSize(&mut width, &mut height)?;
                let pixels = wic.CreateFormatConverter()?;
                pixels.Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )?;
                let corner = WICRect {
                    X: 0,
                    Y: 0,
                    Width: 1,
                    Height: 1,
                };
                let mut pixel = [0; 4];
                pixels.CopyPixels(&corner, 4, &mut pixel)?;
                Ok(Shape {
                    width,
                    height,
                    clear_corner: pixel[3] < 128,
                })
            }
        };
        read().ok()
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

    fn snapshot(session: &Session, app: App) -> Result<Snapshot> {
        let media = session.TryGetMediaPropertiesAsync()?.get()?;
        let timeline = session.GetTimelineProperties()?;
        let start = timeline.StartTime()?.Duration;
        let mut artist = media.Artist()?.to_string();
        if artist.is_empty() {
            artist = media.AlbumArtist()?.to_string();
        }
        let mut title = media.Title()?.to_string();
        if app != App::Spotify {
            (title, artist) = lyrics::web::tidy(&title, &artist);
        }
        Ok(Snapshot {
            title,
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

/// 測試用：瀏覽器裡現在播的音樂的封面
#[cfg(test)]
pub fn covers_now() -> Vec<(Cover, bool)> {
    platform::prepare();
    let mut source = platform::Source::default();
    let mut covers = Vec::new();
    for now in source.read().unwrap() {
        if now.app == App::Spotify {
            continue;
        }
        if let Some(image) = source.cover(&now.id) {
            let mut player = Player::new(now);
            player.saw(image.clone(), platform::shape(&image));
            let music = player.is_music();
            covers.extend(player.cover.map(|cover| (cover, music)));
        }
    }
    covers
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: Shape = Shape {
        width: 150,
        height: 84,
        clear_corner: false,
    };
    const SQUARE: Shape = Shape {
        width: 150,
        height: 150,
        clear_corner: false,
    };
    const LOGO: Shape = Shape {
        clear_corner: true,
        ..SQUARE
    };

    fn playing(id: &str, title: &str, playing: bool) -> Playing {
        Playing {
            id: id.into(),
            app: App::of(id).unwrap(),
            snapshot: Snapshot {
                title: title.into(),
                artist: "Demo".into(),
                playing,
                ..Default::default()
            },
        }
    }

    fn player(id: &str, on: bool, shape: Option<Shape>) -> Player {
        let mut player = Player::new(playing(id, "示範曲", on));
        if shape.is_some() {
            player.saw(vec![1], shape);
        }
        player
    }

    fn chosen(players: &[Player], current: Option<&str>) -> Option<String> {
        choose(players, current).map(|p| p.now.id.clone())
    }

    #[test]
    fn converts_winrt_time() {
        // 2020-01-01T00:00:00Z
        assert_eq!(unix_millis(132_223_104_000_000_000), 1_577_836_800_000.0);
        assert_eq!(unix_millis(0), 0.0);
    }

    #[test]
    fn knows_which_apps_play_music() {
        for (id, app) in [
            ("Spotify.exe", Some(App::Spotify)),
            (
                "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
                Some(App::Spotify),
            ),
            ("Chrome", Some(App::Browser)),
            ("Chrome.UserData.Profile1", Some(App::Browser)),
            ("MSEdge", Some(App::Browser)),
            (
                "Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod",
                Some(App::YouTubeMusic),
            ),
            (
                "music.youtube.com-12345678_abcdefghjkmnp!App",
                Some(App::YouTubeMusic),
            ),
            ("Chrome._crx_abcdefghijklmnop", None),
            (
                "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
                None,
            ),
        ] {
            assert_eq!(App::of(id), app, "{id}");
        }
    }

    #[test]
    fn browser_videos_and_pages_without_covers_are_ignored() {
        assert!(player("Chrome", true, Some(SQUARE)).is_music());
        assert!(!player("Chrome", true, Some(WIDE)).is_music());
        assert!(!player("Chrome", true, Some(LOGO)).is_music());
        assert!(!player("Chrome", true, None).is_music());
        let mut page = player("MSEdge", true, Some(SQUARE));
        page.now.snapshot.artist = "www.example.com".into();
        assert!(!page.is_music());
        page.now.snapshot.artist = "Mr. Demo".into();
        assert!(page.is_music());
    }

    #[test]
    fn the_next_song_shows_at_once_but_a_video_is_dropped_when_its_cover_arrives() {
        let mut player = player("Chrome", true, Some(SQUARE));
        player.update(playing("Chrome", "下一首", true));
        assert!(player.is_music() && player.cover.is_none());
        player.saw(vec![2], Some(WIDE));
        assert!(!player.is_music());
        // 看影片的時候換回音樂
        player.update(playing("Chrome", "又一首", true));
        assert!(!player.is_music());
        player.saw(vec![3], Some(SQUARE));
        assert!(player.is_music());
    }

    #[test]
    fn follows_whichever_is_playing() {
        let both = |spotify, chrome| {
            [
                player("Spotify.exe", spotify, Some(SQUARE)),
                player("Chrome", chrome, Some(SQUARE)),
            ]
        };
        let (spotify, chrome) = (Some("Spotify.exe"), Some("Chrome"));
        let is = |a: Option<String>, b: Option<&str>| assert_eq!(a.as_deref(), b);
        is(chosen(&both(false, true), spotify), chrome);
        is(chosen(&both(true, false), chrome), spotify);
        // 都暫停或都在播時不要跳來跳去
        is(chosen(&both(false, false), chrome), chrome);
        is(chosen(&both(true, true), chrome), chrome);
        is(chosen(&both(false, false), None), spotify);
        // 看影片不會蓋掉暫停的 Spotify
        let video = [
            player("Spotify.exe", false, Some(SQUARE)),
            player("Chrome", true, Some(WIDE)),
        ];
        is(chosen(&video, spotify), spotify);
    }

    #[test]
    fn a_closed_app_is_forgotten() {
        let mut players = vec![player("Chrome", true, Some(SQUARE))];
        follow(&mut players, vec![playing("Spotify.exe", "示範曲", true)]);
        assert_eq!(players.len(), 1);
        assert_eq!(players[0].now.app, App::Spotify);
    }

    #[test]
    fn reads_the_shape_of_a_cover() {
        platform::prepare();
        let icon = include_bytes!("../icons/128x128.png");
        let shape = platform::shape(icon).unwrap();
        assert_eq!((shape.width, shape.height), (128, 128));
        assert_eq!(platform::shape(b"not an image"), None);
    }

    /// 列出這台電腦現在在播的內容，看看判斷得對不對
    #[test]
    #[ignore]
    fn real_media_sessions() {
        platform::prepare();
        let mut source = platform::Source::default();
        println!("所有程式：{:?}", source.ids());
        for now in source.read().unwrap() {
            let shape = source.cover(&now.id).and_then(|c| platform::shape(&c));
            println!("{} {:?} {shape:?}\n  {:?}", now.id, now.app, now.snapshot);
            let mut player = Player::new(now);
            player.saw(Vec::new(), shape);
            println!("  當成音樂：{}", player.is_music());
        }
    }
}
