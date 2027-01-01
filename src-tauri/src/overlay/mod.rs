//! 歌詞畫面。自己一條執行緒：收播放狀態、設定與滑鼠事件，查歌詞，需要時重畫。

mod geometry;
mod island;
mod morph;
mod scene;
mod soft;
mod stage;
mod tactical;
#[cfg(test)]
mod tests;
mod unlock;

use crate::{
    artwork,
    media::Cover,
    net,
    render::{
        capture::Capture,
        fonts::Fonts,
        painter::{Painter, Picture, Rect, Text},
        surface::Surface,
        text::Style,
        tween::Tween,
        Gpu,
    },
    settings::{clamp_lead, write_atomic, Bounds, Layout, Mode, Settings},
    window::{Cover as Covered, Hits, Mouse, Window},
    App,
};
pub use geometry::fit;
use geometry::Tool;
use lyrics::{
    demo, lrclib,
    own::Own,
    session::{Lookup, Lyrics, Session, Status},
    timing::{finish, is_vertical},
    tracker::{self, Snapshot},
    wordlyrics::WordLyrics,
    Line, Track, Version,
};
pub use scene::rgb;
use scene::Scene;
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        mpsc::{Receiver, RecvTimeoutError, Sender},
        Arc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{async_runtime, AppHandle, Manager};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST},
    System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
    System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED},
    UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
};

/// 顯示卡出問題，或這台電腦擷取不到畫面時，隔幾秒再試
const RETRY: f64 = 5.0;
/// 滑鼠移動每秒可能通知上千次，兩次重畫之間至少隔這麼久。
/// 動畫由螢幕更新的速度控制，這裡只要比最快的螢幕還短
const PAUSE: Duration = Duration::from_millis(4);

pub enum Event {
    Media(Option<Snapshot>),
    Cover(Cover),
    /// 這張小封面的清晰版本
    Sharp(Vec<u8>, Cover),
    Settings(Settings),
    NextVersion,
    Reload,
    /// 指定某首歌（tracker::key）的歌詞；None 是改回自動
    Own(String, Option<Box<Own>>),
    /// 這首歌的歌詞再提前幾秒；None 是歸零
    Lead(Option<f64>),
    Mouse(Mouse),
    Command(&'static str),
    /// 只是要重新看一次：視窗移動，或後面的畫面變了
    Look,
    /// 視窗剛顯示，或要隱藏；都有動畫
    Show,
    Hide,
    Begin(Lookup),
    Preview(Lookup, Box<Version>),
    Found(Lookup, Result<Vec<Version>, String>, Vec<Version>),
}

/// 系統匣選單要顯示的歌名和歌詞來源
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub song: Option<String>,
    pub exact: Option<bool>,
    pub source: Option<&'static str>,
    pub index: Option<usize>,
    pub count: usize,
    pub track: Option<Track>,
    /// 現在顯示的是哪一份歌詞
    pub id: String,
    /// 這首歌有使用者自己指定的歌詞
    pub own: bool,
}

pub struct Setup {
    pub app: AppHandle,
    pub window: Window,
    pub settings: Settings,
    pub sender: Sender<Event>,
    pub events: Receiver<Event>,
    pub fonts: PathBuf,
    pub demo: bool,
    /// 開啟後先顯示一下的話
    pub greeting: Option<String>,
}

pub fn spawn(setup: Setup) {
    std::thread::Builder::new()
        .name("overlay".into())
        .spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            }
            Overlay::new(setup).run()
        })
        .expect("無法建立畫面執行緒");
}

fn now() -> f64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs_f64()
}

struct Overlay {
    app: AppHandle,
    window: Window,
    sender: Sender<Event>,
    events: Receiver<Event>,
    scene: Scene,
    session: Session,
    words: Arc<async_runtime::Mutex<WordLyrics>>,
    /// 畫面上的歌詞；切換直橫式時會慢半拍跟上 session
    shown: Option<Lyrics>,
    /// 畫面上是哪一種樣子，慢半拍跟上設定
    mode: Mode,
    /// 換成靈動島或全螢幕之前貼齊分割的位置，回來時放回去
    split: Option<Bounds>,
    /// 正在離開螢幕，動畫結束才真的隱藏
    hiding: bool,
    report: Report,
    choices_file: PathBuf,
    own_file: PathBuf,
    /// 歌曲和哪一份歌詞 → 另外提前幾秒；換一份歌詞後時間通常不同
    leads: HashMap<String, f64>,
    leads_file: PathBuf,
    demo: Option<f64>,
    greeting: Option<String>,
    others: Others,
    /// 正在避免螢幕自動關閉
    awake: bool,
    /// 找到過的清晰封面
    sharp: artwork::Found,
    screen: Screen,
}

/// 讀出存檔；沒有或壞掉就當成空的
fn read<T: serde::de::DeserializeOwned + Default>(file: &Path) -> T {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save(file: &Path, value: &impl serde::Serialize) {
    let saved = serde_json::to_string_pretty(value)
        .map_err(std::io::Error::from)
        .and_then(|text| write_atomic(file, &text));
    if let Err(e) = saved {
        eprintln!("{} 存檔失敗：{e}", file.display());
    }
}

/// 調整某一首的時間；回到零就不用記
fn adjust_lead(leads: &mut HashMap<String, f64>, key: String, change: Option<f64>) {
    let old = leads.get(&key).copied().unwrap_or(0.0);
    match change.map_or(0.0, |change| clamp_lead(old + change)) {
        0.0 => leads.remove(&key),
        lead => leads.insert(key, lead),
    };
}

/// 還不知道歌詞時，自動的方向維持原樣
fn wanted_layout(direction: &str, lines: &[Line], current: Layout) -> Layout {
    match direction {
        "vertical" => Layout::Mincho,
        "horizontal" => Layout::Classic,
        _ if lines.is_empty() => current,
        _ if is_vertical(lines) => Layout::Mincho,
        _ => Layout::Classic,
    }
}

/// 其他程式全螢幕時要不要讓開
#[derive(Default)]
struct Others {
    check_at: f64,
    /// 這次全螢幕期間已經隱藏過；使用者又叫出來就不再藏
    yielded: bool,
    /// 目前的隱藏是自動的，結束後要恢復
    hid: bool,
}

#[derive(Debug, PartialEq)]
enum Step {
    Stay,
    Hide,
    Show,
}

impl Others {
    fn step(&mut self, covered: bool, hide: bool, visible: bool) -> Step {
        self.hid &= !visible;
        if covered && hide {
            if !self.yielded {
                self.yielded = true;
                if visible {
                    self.hid = true;
                    return Step::Hide;
                }
            }
            return Step::Stay;
        }
        self.yielded = false;
        match std::mem::take(&mut self.hid) {
            true => Step::Show,
            false => Step::Stay,
        }
    }
}

impl Overlay {
    fn new(setup: Setup) -> Self {
        let state = setup.app.state::<App>();
        let choices_file = state.dir.join("choices.json");
        let leads_file = state.dir.join("leads.json");
        let own_file = state.dir.join("own-lyrics.json");
        let mut session = Session::new(read(&choices_file));
        session.own = read(&own_file);
        let words = WordLyrics::new(state.dir.join("amll-index.jsonl"));
        Self {
            screen: Screen::new(setup.window.clone(), setup.fonts, setup.sender.clone()),
            scene: Scene::new(setup.settings),
            session,
            words: Arc::new(async_runtime::Mutex::new(words)),
            shown: None,
            mode: Mode::Window,
            split: None,
            hiding: false,
            report: Report::default(),
            choices_file,
            own_file,
            leads: read(&leads_file),
            leads_file,
            demo: setup.demo.then_some(0.0),
            greeting: setup.greeting,
            others: Others::default(),
            awake: false,
            sharp: Default::default(),
            app: setup.app,
            window: setup.window,
            sender: setup.sender,
            events: setup.events,
        }
    }

    fn run(mut self) {
        if self.demo.is_none() {
            let (words, app) = (self.words.clone(), self.app.clone());
            async_runtime::spawn(async move {
                let client = app.state::<App>().http.clone();
                let get = |url: String| fetch(client.clone(), url);
                let _ = words.lock().await.load(&get).await;
            });
        }
        let mut ready = false;
        self.scene.presence = Tween::at(0.0);
        loop {
            let stepped = Instant::now();
            self.step(now());
            if !ready {
                // 第一張畫好才顯示，避免閃一下
                ready = true;
                self.window.show();
                self.appear(now());
                if let Some(words) = self.greeting.take() {
                    self.scene.greet(words, now());
                }
                crate::refresh_tray(&self.app);
            }
            let wait = if self.window.visible() {
                self.scene.next_step(now())
            } else {
                1.0
            };
            let mut next = match self.events.recv_timeout(Duration::from_secs_f64(wait)) {
                Ok(event) => Some(event),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            std::thread::sleep(PAUSE.saturating_sub(stepped.elapsed()));
            // 累積的通知一次處理完再畫
            while let Some(event) = next {
                self.handle(event);
                next = self.events.try_recv().ok();
            }
        }
    }

    // ---------- 事件 ----------

    fn handle(&mut self, event: Event) {
        match event {
            Event::Media(snapshot) if self.demo.is_none() => self.follow(snapshot.as_ref()),
            Event::Media(_) => {}
            Event::Cover(cover) => match self.sharp.get(&cover.image) {
                Some(image) => {
                    let image = image.clone();
                    self.show_cover(Cover { image, ..cover });
                }
                None => {
                    if artwork::is_small(&cover.image) {
                        self.sharpen(cover.clone());
                    }
                    self.show_cover(cover);
                }
            },
            Event::Sharp(small, cover) => {
                self.sharp.add(small.clone(), cover.image.clone());
                // 找到時可能已經換歌了
                if self.screen.art.as_ref() == Some(&small) {
                    self.show_cover(cover);
                }
            }
            Event::Settings(settings) => {
                let old = std::mem::replace(&mut self.scene.settings, settings);
                // 重設視窗位置時不用重新載入歌詞
                if old.vertical() != self.scene.settings.vertical() {
                    self.shown = None;
                }
            }
            Event::NextVersion => {
                if self.session.next_version() {
                    self.save_choices();
                }
            }
            Event::Reload => {
                if let Some(lookup) = self.session.reload() {
                    self.save_choices();
                    self.schedule(lookup);
                }
            }
            Event::Own(key, own) => {
                let lookup = self.session.set_own(&key, own.map(|own| *own));
                save(&self.own_file, &self.session.own);
                self.save_choices();
                if let Some(lookup) = lookup {
                    self.schedule(lookup);
                }
            }
            Event::Lead(change) => {
                if let Some(key) = self.lead_key() {
                    adjust_lead(&mut self.leads, key, change);
                    save(&self.leads_file, &self.leads);
                    self.scene.song_lead = self.song_lead();
                }
            }
            Event::Mouse(mouse) => self.mouse(mouse),
            Event::Command(name) => crate::run_command(&self.app, name),
            Event::Look => {}
            Event::Show => self.appear(now()),
            // 還在離開時又按一次，就是反悔
            Event::Hide if self.hiding => self.appear(now()),
            Event::Hide => self.vanish(now()),
            Event::Begin(lookup) => {
                if self.session.begin(&lookup) {
                    self.search(lookup);
                }
            }
            Event::Preview(lookup, version) => self.session.preview(&lookup, &version),
            Event::Found(lookup, lrclib, amll) => {
                if let Some(retry) = self.session.finish(&lookup, lrclib, amll) {
                    self.schedule(retry);
                }
            }
        }
    }

    fn mouse(&mut self, mouse: Mouse) {
        let scale = self.window.scale();
        let at = |x: i32, y: i32| (x as f32 / scale, y as f32 / scale);
        let command = match mouse {
            Mouse::Move => None, // 位置在 step 裡讀
            Mouse::Press(x, y) => self.scene.press(at(x, y), now()),
            Mouse::Release(x, y) => self.scene.release(Some(at(x, y))),
            Mouse::Cancel => self.scene.release(None),
        };
        self.slide();
        if let Some(command) = command {
            crate::run_command(&self.app, command);
        }
    }

    /// 拖著字級的滑桿：滑鼠到哪裡就改到哪裡，超出視窗也跟著
    fn slide(&mut self) {
        if !self.scene.sliding() {
            return;
        }
        let Some((x, _)) = self.window.pointer_anywhere() else {
            return;
        };
        if let Some(size) = self.scene.size_at(x as f32 / self.window.scale()) {
            self.scene.settings = crate::update(&self.app, |s| s.set_size(size));
        }
    }

    // ---------- 出現、離開、換樣子 ----------

    fn appear(&mut self, now: f64) {
        self.hiding = false;
        self.scene.presence.go(1.0, now, 0.45);
    }

    fn vanish(&mut self, now: f64) {
        self.hiding = true;
        self.scene.presence.go(0.0, now, 0.28);
    }

    /// 小視窗、靈動島和全螢幕之間的切換
    fn follow_mode(&mut self, now: f64) {
        let mode = self.scene.settings.mode();
        if mode == self.mode {
            return;
        }
        if self.mode == Mode::Window {
            self.split = self.window.snapped();
        }
        self.mode = mode;
        // 回到小視窗時，等放好位置才打開，途中的位置才不會被記下來
        if mode != Mode::Window {
            self.window.set_snappable(false);
        }
        crate::drag::pause(mode != Mode::Window);
        // 靈動島一律橫式，直式的標點要換回來
        self.shown = None;
        let settings = &self.scene.settings;
        let here = self.window.here();
        let to = match mode {
            Mode::Full => here.map(|m| m.full),
            Mode::Island => here.map(|m| m.dock()),
            Mode::Window => {
                let split = self.split.take();
                let normal = self.window.home(settings.layout, settings.bounds());
                self.window.set_normal(normal);
                let to = self.window.home(settings.layout, split.or(normal));
                if split.is_some() && to == split {
                    self.window.hold_at(to);
                }
                to
            }
        };
        self.leap(to, now);
        self.window.set_snappable(mode == Mode::Window);
        if mode == Mode::Full {
            self.window.raise();
        }
    }

    /// 移到新的位置，換成新的樣子；看得到的時候用動畫連起來
    fn leap(&mut self, to: Option<Bounds>, now: f64) {
        let line = self.scene.line();
        self.scene.leap();
        let Some(to) = to else { return };
        let glass = self.scene.behind_glass();
        if self.screen.leave(line, to, glass, now) {
            self.scene.leaping = true;
            self.scene.arriving = Tween::at(0.0);
        }
        if let Err(e) = self.window.put(to) {
            eprintln!("視窗移動失敗：{e}");
        }
    }

    // ---------- 封面 ----------

    fn show_cover(&mut self, cover: Cover) {
        // 同一張專輯的下一首，封面沒變就不用換
        if self.screen.art.as_ref() != Some(&cover.image) {
            self.screen.set_art(cover.image);
            self.scene.turned = Tween::at(1.0);
        }
        self.scene.cover = Some((cover.title, cover.artist));
    }

    /// 先顯示小的，找到清晰的再換上
    fn sharpen(&self, cover: Cover) {
        let sender = self.sender.clone();
        let client = self.app.state::<App>().http.clone();
        async_runtime::spawn(async move {
            let Cover {
                title,
                artist,
                image: small,
            } = cover;
            if let Some(image) = artwork::find(&client, &title, &artist, &small).await {
                let cover = Cover {
                    title,
                    artist,
                    image,
                };
                let _ = sender.send(Event::Sharp(small, cover));
            }
        });
    }

    // ---------- 歌詞 ----------

    fn follow(&mut self, snapshot: Option<&Snapshot>) {
        self.scene.tracker.update(snapshot, now() * 1000.0);
        let lookup = self.session.follow(self.scene.tracker.track.as_ref());
        if let Some(lookup) = lookup {
            self.schedule(lookup);
        }
    }

    fn schedule(&self, lookup: Lookup) {
        let sender = self.sender.clone();
        async_runtime::spawn(async move {
            tokio::time::sleep(lookup.after).await;
            let _ = sender.send(Event::Begin(lookup));
        });
    }

    fn search(&self, lookup: Lookup) {
        let (sender, words) = (self.sender.clone(), self.words.clone());
        let client = self.app.state::<App>().http.clone();
        async_runtime::spawn(async move {
            let get = |url: String| fetch(client.clone(), url);
            let first = |version: &Version| {
                let _ = sender.send(Event::Preview(lookup.clone(), Box::new(version.clone())));
            };
            let (lrclib, amll) = tokio::join!(lrclib::collect(&lookup.track, get, first), async {
                words.lock().await.candidates(&lookup.track, get).await
            });
            // 逐字歌詞只是加分，拿不到就算了
            let amll = amll.unwrap_or_else(|e| {
                eprintln!("AMLL 查詢失敗：{e}");
                Vec::new()
            });
            let _ = sender.send(Event::Found(lookup, lrclib, amll));
        });
    }

    fn save_choices(&self) {
        save(&self.choices_file, &self.session.choices);
    }

    /// 沒有歌詞時沒有東西可以調
    fn lead_key(&self) -> Option<String> {
        let lyrics = &self.session.lyrics;
        let track = self.scene.tracker.track.as_ref()?;
        (!lyrics.lines.is_empty()).then(|| format!("{}|{}", tracker::key(track), lyrics.id))
    }

    fn song_lead(&self) -> f64 {
        let lead = self.lead_key().and_then(|key| self.leads.get(&key));
        lead.copied().map_or(0.0, clamp_lead)
    }

    /// 示範模式：一首四十秒的歌一直重播
    fn play_demo(&mut self, now: f64) {
        let Some(start) = self.demo else { return };
        if now < start + demo::DURATION {
            return;
        }
        self.demo = Some(now);
        let snapshot = Snapshot {
            title: "示範曲".into(),
            artist: "Demo".into(),
            duration: demo::DURATION,
            updated_at: now * 1000.0,
            playing: true,
            ..Default::default()
        };
        self.scene.tracker.update(Some(&snapshot), now * 1000.0);
        let (lines, timing) = finish(&demo::lines(), demo::DURATION);
        self.session.lyrics = Lyrics {
            status: Status::Ok,
            lines,
            timing,
            ..Default::default()
        };
    }

    /// 方向由使用者決定，或自動：沒有英文的日文歌用直式，其他用橫式。
    /// 兩種版面的視窗位置不同，用動畫連起來
    fn show_lyrics(&mut self, now: f64) {
        let current = self.scene.settings.layout;
        let lyrics = &self.session.lyrics;
        let wanted = wanted_layout(&self.scene.settings.direction, &lyrics.lines, current);
        if wanted != current {
            let next = crate::update(&self.app, |s| s.layout = wanted);
            // 模式也在這時變了的話，下一次再處理
            let to = match next.mode() {
                mode if mode != self.mode => None,
                Mode::Window => {
                    let normal = self.window.home(wanted, next.bounds());
                    // 和其他視窗分割畫面時，換歌要留在原地
                    let split = self.window.snapped();
                    if split.is_some() {
                        self.window.set_normal(normal);
                    }
                    split.or(normal)
                }
                Mode::Full => self.window.bounds(),
                Mode::Island => None,
            };
            self.scene.settings = next;
            if self.mode != Mode::Island {
                self.leap(to, now);
                self.shown = None;
            }
        }
        let lyrics = &self.session.lyrics;
        if self.shown.as_ref() != Some(lyrics) {
            self.scene.set_lyrics(lyrics.clone());
            self.shown = Some(lyrics.clone());
            self.scene.song_lead = self.song_lead();
        }
    }

    fn tell_tray(&mut self) {
        let lyrics = &self.session.lyrics;
        let report = Report {
            song: scene::song(&self.scene.tracker),
            exact: (!lyrics.lines.is_empty())
                .then_some(lyrics.timing == lyrics::timing::Timing::Exact),
            source: lyrics.source,
            index: lyrics.index,
            count: lyrics.count,
            id: lyrics.id.clone(),
            own: self.session.own.contains_key(&self.scene.tracker.key()),
            track: self.scene.tracker.track.clone(),
        };
        if report != self.report {
            self.report = report.clone();
            crate::set_report(&self.app, report);
        }
    }

    /// 彈琴時不會碰鍵盤滑鼠，全螢幕播放中不要讓螢幕關掉
    fn keep_awake(&mut self) {
        let wanted =
            self.scene.settings.fullscreen && self.scene.tracker.playing && self.window.visible();
        if wanted != self.awake {
            self.awake = wanted;
            let state = match wanted {
                true => ES_CONTINUOUS | ES_DISPLAY_REQUIRED,
                false => ES_CONTINUOUS,
            };
            unsafe { SetThreadExecutionState(state) };
        }
    }

    /// 每秒看一次有沒有其他程式全螢幕
    fn watch_others(&mut self, now: f64) {
        if now < self.others.check_at {
            return;
        }
        self.others.check_at = now + 1.0;
        let hide = self.scene.settings.other_fullscreen == "hide";
        // 自己占滿螢幕時不用讓
        let covered = match self.scene.settings.fullscreen {
            true => Covered::None,
            false => self.window.covered(),
        };
        // 改了解析度、縮放比例或工作列的位置，靈動島要跟著回到正上方。
        // 獨佔全螢幕的遊戲蓋在上面時先不動，免得打擾它，之後再回去
        if self.mode == Mode::Island && covered != Covered::Above {
            if let Some(dock) = self.window.here().map(|m| m.dock()) {
                if self.window.bounds() != Some(dock) {
                    let _ = self.window.put(dock);
                }
            }
        }
        self.scene.yielding = self.mode == Mode::Island && covered != Covered::None;
        let visible = self.window.visible();
        match self.others.step(covered != Covered::None, hide, visible) {
            Step::Hide => self.vanish(now),
            Step::Show => {
                self.window.show();
                self.appear(now);
            }
            // 被全螢幕的程式蓋住時不搶回最上層：獨佔全螢幕的遊戲會因此縮下去，
            // 使用者回到遊戲後又搶一次，就一直跳出來。要看歌詞可以自己叫出來
            Step::Stay => return,
        }
        crate::refresh_tray(&self.app);
    }

    // ---------- 畫面 ----------

    fn step(&mut self, now: f64) {
        self.watch_others(now);
        self.keep_awake();
        self.play_demo(now);
        self.slide();
        if let Some(command) = self.scene.repeat(now) {
            crate::run_command(&self.app, command);
        }
        self.follow_mode(now);
        self.show_lyrics(now);
        self.tell_tray();
        if self.hiding && !self.scene.presence.moving(now) {
            self.hiding = false;
            self.window.hide();
            crate::refresh_tray(&self.app);
        }

        let scale = self.window.scale();
        let locked = self.scene.settings.locked;
        let pointer = match self.mode {
            Mode::Full => self.window.pointer(),
            // 鎖定時滑鼠穿透，要自己問，才知道要不要出現解鎖按鈕
            Mode::Window if locked => self.window.cursor(),
            Mode::Window => self.window.pointer(),
            // 平常滑鼠會穿透，要自己問；鎖定時也要知道有沒有碰到上緣
            Mode::Island => self.window.cursor(),
        };
        let pointer = pointer.map(|(x, y)| (x as f32 / scale, y as f32 / scale));
        self.scene.point(pointer, now);
        self.screen.draw(&mut self.scene, scale, now);
        self.window.set_click_through(match self.mode {
            Mode::Full => false,
            Mode::Window => locked && !self.scene.on_unlock(),
            // 視窗比島大，空白的地方不能擋住後面
            Mode::Island => !self.scene.on_island() && !self.scene.on_unlock(),
        });
        self.window.set_hits(self.hits(scale, now));
    }

    fn hits(&self, scale: f32, now: f64) -> Hits {
        let px = |r: &Rect| Rect::new(r.x * scale, r.y * scale, r.w * scale, r.h * scale);
        if self.scene.settings.locked && !self.scene.settings.fullscreen {
            // 只有解鎖按鈕收得到滑鼠
            let tip = |r: Rect| (px(&r), Tool::Unlock.tip(&self.scene.settings));
            return Hits {
                buttons: self.scene.unlock.target().into_iter().map(tip).collect(),
                layout: self.scene.settings.layout,
                modal: true,
                passive: self.mode == Mode::Island,
                ..Default::default()
            };
        }
        let bar = &self.scene.toolbar;
        let area = match self.mode {
            Mode::Island => self.scene.island.rect,
            _ => bar.rect,
        };
        Hits {
            bar: Some(px(&area)),
            song: bar.song.as_ref().map(px),
            buttons: bar
                .buttons
                .iter()
                .map(|b| (px(&b.1), b.0.tip(&self.scene.settings)))
                .collect(),
            grip: px(&self.scene.view().grip()),
            edge: match self.mode {
                Mode::Window => 6.0 * scale,
                _ => 0.0,
            },
            layout: self.scene.settings.layout,
            full: self.scene.settings.fullscreen,
            idle: self.scene.idle(now),
            modal: self.scene.sizing(),
            passive: self.mode == Mode::Island,
        }
    }
}

async fn fetch(client: reqwest::Client, url: String) -> Result<lyrics::Reply, String> {
    net::get(&client, &url).await
}

/// 顯示卡上的東西。壞掉時整組重建
struct Screen {
    window: Window,
    fonts: PathBuf,
    sender: Sender<Event>,
    parts: Option<(Painter, Surface)>,
    capture: Option<Capture>,
    /// 上次畫的內容，以及玻璃當時在看的位置
    last: Option<Picture>,
    seen: Option<(i32, i32, u32, u32)>,
    art: Option<Vec<u8>>,
    retry_at: f64,
    capture_retry_at: f64,
    hidden: bool,
    /// 換樣子的動畫
    leap: Option<Leap>,
}

/// 從一種樣子變成另一種。畫在另一個蓋滿螢幕的視窗上，自己的視窗先移到新的位置等著，
/// 這樣不用每一張都改視窗大小，也不會看到移動的瞬間
struct Leap {
    from: Picture,
    at: (i32, i32),
    line: String,
    area: Bounds,
    /// 準備好了才開始計時；準備的時間算進去的話，一開始就會跳過一大段
    start: Option<f64>,
    surface: Surface,
    last: Option<Picture>,
    /// 量過的字，途中每一張都要用
    sizes: Vec<(String, Style, (f32, f32))>,
}

impl Screen {
    fn new(window: Window, fonts: PathBuf, sender: Sender<Event>) -> Self {
        Self {
            window,
            fonts,
            sender,
            parts: None,
            capture: None,
            last: None,
            seen: None,
            art: None,
            retry_at: 0.0,
            capture_retry_at: 0.0,
            hidden: false,
            leap: None,
        }
    }

    /// 開始從現在的畫面變成別的樣子；做不到就回傳 false，直接換過去
    /// glass：新的樣子要折射後面的畫面，先開始擷取，到的時候才不會先閃過一般樣式
    fn leave(&mut self, line: String, to: Bounds, glass: bool, now: f64) -> bool {
        let old = self.leap.take();
        if !self.window.visible() {
            self.reveal(old.as_ref().map(|l| &l.surface));
            return false;
        }
        if let Err(e) = self.look_wide() {
            eprintln!("動畫開始時玻璃看不到後面：{e}");
        }
        self.watch_behind(glass, now);
        let veiled = old.is_some();
        let made = self.try_leave(old, line, to);
        match made {
            Ok(leap) => self.leap = leap,
            Err(e) => eprintln!("換樣子的動畫做不出來：{e}"),
        }
        if self.leap.is_none() && veiled {
            self.reveal(None);
        }
        self.leap.is_some()
    }

    /// 動畫畫在整個螢幕上，玻璃的字一開始還要折射後面，所以先拿整個螢幕的畫面
    fn look_wide(&mut self) -> windows::core::Result<()> {
        let wanted =
            |p: &Picture| !p.refract && (p.frost > 0.0 || p.texts.iter().any(|t| t.paint.glass));
        let (Some((painter, _)), Some(capture)) = (&mut self.parts, &self.capture) else {
            return Ok(());
        };
        if !self.last.as_ref().is_some_and(wanted) {
            return Ok(());
        }
        let (Some(monitor), Some(screen)) = (self.window.here(), capture.screen()?) else {
            return Ok(());
        };
        let area = monitor.full;
        let at = (area.x - capture.origin.0, area.y - capture.origin.1);
        painter.glass.take(&screen, at, (area.width, area.height))?;
        // 換回自己的視窗時要重新拿
        self.seen = None;
        Ok(())
    }

    /// 換回自己的視窗；from 是動畫畫在哪裡，已經放掉的話是 None
    fn reveal(&self, from: Option<&Surface>) {
        if let Some((_, own)) = &self.parts {
            // 等剛畫好的那張真的準備好再換
            self.window.settle();
            if let Err(e) = own.take_over(from.unwrap_or(own)) {
                eprintln!("動畫結束後換不回來：{e}");
            }
        }
        self.window.uncover();
    }

    fn try_leave(
        &mut self,
        old: Option<Leap>,
        line: String,
        to: Bounds,
    ) -> windows::core::Result<Option<Leap>> {
        let (Some((painter, shown)), Some(own)) = (&mut self.parts, self.window.bounds()) else {
            return Ok(None);
        };
        // 途中又換的話，從現在看到的樣子接下去
        let (from, at, area, surface) = match old {
            Some(Leap {
                last: Some(last),
                area,
                surface,
                ..
            }) => (last, (area.x, area.y), Some(area), Some(surface)),
            _ => match self.last.take() {
                Some(last) => (last, (own.x, own.y), None, None),
                None => return Ok(None),
            },
        };
        let area = match (area, self.window.here()) {
            (Some(area), _) => area,
            (None, Some(monitor)) => monitor.full,
            _ => return Ok(None),
        };
        // 換到別的螢幕就不連了
        let middle = (to.x + to.width as i32 / 2, to.y + to.height as i32 / 2);
        if !(area.x..area.x + area.width as i32).contains(&middle.0)
            || !(area.y..area.y + area.height as i32).contains(&middle.1)
        {
            return Ok(None);
        }
        let size = (area.width, area.height);
        let fresh = surface.is_none();
        let surface = match surface {
            Some(surface) => surface,
            None => shown.beside(HWND(self.window.veil as _), size)?,
        };
        let mut leap = Leap {
            at: (at.0 - area.x, at.1 - area.y),
            from,
            line,
            area,
            start: None,
            surface,
            last: None,
            sizes: Vec::new(),
        };
        if fresh {
            // 第一張和現在一模一樣，蓋上去時才看不出來
            let shot = morph::Shot {
                picture: &leap.from,
                at: leap.at,
                line: &leap.line,
            };
            let first = morph::blend(&shot, &shot, size, 0.0, |t| {
                painter.text.measure(&t.text, &t.style).unwrap_or_default()
            });
            painter.paint(&first, &leap.surface.target()?)?;
            leap.surface.present()?;
            leap.last = Some(first);
            // 先蓋上去再換，換好才能移動自己的視窗
            self.window.cover_up(area);
            if let Err(e) = leap.surface.take_over(shown) {
                self.window.uncover();
                return Err(e);
            }
        }
        Ok(Some(leap))
    }

    /// 畫換樣子的途中。回傳 false 代表結束了，換自己的視窗畫
    fn try_leap(&mut self, scene: &mut Scene, scale: f32, now: f64) -> windows::core::Result<bool> {
        let (Some(leap), Some((painter, shown)), Some(own)) =
            (&mut self.leap, &mut self.parts, self.window.bounds())
        else {
            return Ok(false);
        };
        let begun = Instant::now();
        let since = leap.start.map(|start| now - start);
        if since.is_some_and(|s| s >= morph::LENGTH) || !self.window.visible() {
            return Ok(false);
        }
        if !painter.has_art() {
            scene.cover = None;
        }
        scene.accent = painter.accent;
        let to = scene.picture(&painter.text, (own.width, own.height), scale, false, now);
        let Some(since) = since else {
            // 占滿螢幕的字很大，形狀要算一陣子。這時畫面還停在原本的樣子
            painter.prepare(&to.texts)?;
            shown.resize((own.width, own.height))?;
            leap.start = Some(now + begun.elapsed().as_secs_f64());
            return Ok(true);
        };
        let line = scene.line();
        let area = leap.area;
        let sizes = RefCell::new(&mut leap.sizes);
        let measure = |t: &Text| {
            let mut sizes = sizes.borrow_mut();
            if let Some(known) = sizes.iter().find(|s| s.0 == t.text && s.1 == t.style) {
                return known.2;
            }
            let size = painter.text.measure(&t.text, &t.style).unwrap_or_default();
            sizes.push((t.text.clone(), t.style.clone(), size));
            size
        };
        let picture = morph::blend(
            &morph::Shot {
                picture: &leap.from,
                at: leap.at,
                line: &leap.line,
            },
            &morph::Shot {
                picture: &to,
                at: (own.x - area.x, own.y - area.y),
                line: &line,
            },
            (area.width, area.height),
            morph::eased(since),
            measure,
        );
        painter.paint(&picture, &leap.surface.target()?)?;
        leap.surface.present()?;
        leap.last = Some(picture);
        Ok(true)
    }

    fn set_art(&mut self, image: Vec<u8>) {
        if let Some((painter, _)) = &mut self.parts {
            painter.set_art(&image);
        }
        self.art = Some(image);
        self.last = None;
    }

    fn draw(&mut self, scene: &mut Scene, scale: f32, now: f64) {
        // 還沒畫過第一張時視窗是隱藏的，但仍然要畫
        if self.last.is_some() && !self.window.visible() {
            self.capture = None;
            return;
        }
        if now < self.retry_at {
            return;
        }
        let mut done = Ok(());
        if self.leap.is_some() {
            match self.try_leap(scene, scale, now) {
                Ok(true) => return,
                Ok(false) => {}
                Err(e) => done = Err(e),
            }
            scene.leaping = false;
            scene.arriving.go(1.0, now, 0.35);
            self.last = None;
        }
        let done = done.and_then(|_| self.try_draw(scene, scale, now));
        if let Some(leap) = self.leap.take() {
            self.reveal(Some(&leap.surface));
        }
        if let Err(e) = done {
            eprintln!("繪製失敗，稍後重試：{e}");
            self.parts = None;
            self.capture = None;
            self.last = None;
            self.retry_at = now + RETRY;
        }
    }

    fn try_draw(&mut self, scene: &mut Scene, scale: f32, now: f64) -> windows::core::Result<()> {
        let Some(bounds) = self.window.bounds() else {
            return Ok(());
        };
        let size = (bounds.width, bounds.height);
        if self.parts.is_none() {
            let gpu = Gpu::new()?;
            let surface = Surface::new(&gpu, self.window.hwnd(), size)?;
            let mut painter = Painter::new(gpu, Fonts::new(&self.fonts)?)?;
            if let Some(art) = &self.art {
                painter.set_art(art);
            }
            self.parts = Some((painter, surface));
        }
        let glass = self.watch_behind(scene.behind_glass(), now);
        let (painter, surface) = self.parts.as_mut().unwrap();

        let mut changed = false;
        let mut ready = false;
        if let Some(capture) = self.capture.as_mut().filter(|_| glass) {
            let at = (bounds.x - capture.origin.0, bounds.y - capture.origin.1);
            let place = (at.0, at.1, size.0, size.1);
            let fresh = capture.update();
            if let Some(screen) = capture.screen()? {
                ready = true;
                if fresh || self.seen != Some(place) {
                    changed = painter.glass.look_behind(&screen, at, size)?;
                    self.seen = Some(place);
                }
            }
        }
        if !painter.has_art() {
            scene.cover = None;
        }
        scene.accent = painter.accent;
        let picture = scene.picture(&painter.text, size, scale, ready, now);
        // 沒有字的時候，後面怎麼變都不影響
        changed &= !picture.texts.is_empty() || picture.frost > 0.0;
        if !changed && self.last.as_ref() == Some(&picture) {
            return Ok(());
        }
        surface.resize(size)?;
        painter.paint(&picture, &surface.target()?)?;
        surface.present()?;
        self.last = Some(picture);
        Ok(())
    }

    /// 開始或停止擷取後面的畫面；回傳能不能用玻璃
    fn watch_behind(&mut self, wanted: bool, now: f64) -> bool {
        if wanted != self.hidden {
            let done = self.window.set_hidden_from_capture(wanted);
            // 拍得到自己的話畫面會無限重疊，寧可不用玻璃
            self.hidden = wanted && done;
        }
        if !self.hidden {
            self.capture = None;
            self.seen = None;
            return false;
        }
        let monitor = unsafe { MonitorFromWindow(self.window.hwnd(), MONITOR_DEFAULTTONEAREST) };
        if self.capture.as_ref().is_some_and(|c| c.monitor == monitor) {
            return true;
        }
        self.capture = None;
        self.seen = None;
        let Some((painter, _)) = self.parts.as_ref().filter(|_| now >= self.capture_retry_at)
        else {
            return false;
        };
        let sender = self.sender.clone();
        let wake = move || drop(sender.send(Event::Look));
        match Capture::new(&painter.gpu, monitor, false, wake) {
            Ok(capture) => self.capture = Some(capture),
            Err(e) => {
                eprintln!("擷取不到後面的畫面，先用一般樣式：{e}");
                self.capture_retry_at = now + RETRY;
            }
        }
        self.capture.is_some()
    }
}
