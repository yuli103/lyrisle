//! 詞島：視窗、系統匣、快捷鍵、設定與播放狀態。
//! 畫面在 overlay/ 與 render/，歌詞的搜尋與比對在 crates/lyrics。

mod artwork;
mod autostart;
mod drag;
mod finder;
mod media;
mod net;
mod overlay;
mod preferences;
mod settings;
mod tray;
mod update;
mod window;

use ::render::{self, lang, say, tactical};
use overlay::{Event, Report};
use settings::{Layout, Mode, Settings};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, Mutex, MutexGuard},
    time::Duration,
};
use tauri::{AppHandle, Manager, RunEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use window::{Handlers, Window};

pub(crate) const HOTKEYS: [(&str, &str); 8] = [
    ("fullscreen", "Ctrl+Alt+F"),
    ("island", "Ctrl+Alt+I"),
    ("lock", "Ctrl+Alt+L"),
    ("visible", "Ctrl+Alt+H"),
    ("bigger", "Ctrl+Alt+="),
    ("smaller", "Ctrl+Alt+-"),
    ("earlier", "Ctrl+Alt+."),
    ("later", "Ctrl+Alt+,"),
];

pub(crate) struct App {
    dir: PathBuf,
    settings: Mutex<Settings>,
    report: Mutex<Report>,
    taken: Mutex<Vec<&'static str>>,
    save: mpsc::Sender<()>,
    overlay: mpsc::Sender<Event>,
    pub(crate) window: Window,
    http: reqwest::Client,
    preferences: preferences::Preferences,
    finder: finder::Finder,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    pub(crate) fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }
    pub(crate) fn report(&self) -> Report {
        lock(&self.report).clone()
    }
    pub(crate) fn taken_hotkeys(&self) -> Vec<&'static str> {
        lock(&self.taken).clone()
    }
    fn settings_file(&self) -> PathBuf {
        self.dir.join("settings.json")
    }
    fn tell(&self, event: Event) {
        let _ = self.overlay.send(event);
    }
    fn show(&self) {
        self.window.show();
        self.window.raise();
        self.tell(Event::Show);
    }
    fn save_now(&self) {
        if let Err(e) = self.settings().save(&self.settings_file()) {
            eprintln!("設定存檔失敗：{e}");
        }
    }
}

/// 修改設定，並通知畫面、系統匣和存檔
fn update(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> Settings {
    let state = app.state::<App>();
    let next = {
        let mut settings = lock(&state.settings);
        change(&mut settings);
        settings.clone()
    };
    lang::set(&next.language);
    tactical::set(&next.panels);
    state.tell(Event::Settings(next.clone()));
    let _ = state.save.send(());
    refresh_tray(app);
    next
}

/// 選單只能在主執行緒上改；畫面的執行緒不用等它改完
fn refresh_tray(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(e) = tray::refresh(&handle) {
            eprintln!("系統匣更新失敗：{e}");
        }
        preferences::refresh(&handle);
        finder::refresh(&handle);
    });
}

fn set_report(app: &AppHandle, report: Report) {
    *lock(&app.state::<App>().report) = report;
    refresh_tray(app);
}

/// 歌詞占滿目前的螢幕，或回到原本的小視窗
fn set_fullscreen(app: &AppHandle, on: bool) {
    let state = app.state::<App>();
    let win = &state.window;
    if state.settings().fullscreen == on {
        return;
    }
    // 視窗由畫面的執行緒移動，才能配合動畫
    update(app, |s| s.fullscreen = on);
    if on {
        state.show();
        win.focus();
        refresh_tray(app);
    }
}

/// 固定到螢幕正上方，或回到原本的小視窗；全螢幕時按就直接換過去
fn toggle_island(app: &AppHandle) {
    let state = app.state::<App>();
    update(app, |s| {
        (s.island, s.fullscreen) = (s.mode() != Mode::Island, false)
    });
    if !state.window.visible() {
        state.show();
        refresh_tray(app);
    }
}

/// 工具列、快捷鍵與系統匣共用的指令
pub(crate) fn run_command(app: &AppHandle, name: &str) {
    let state = app.state::<App>();
    let win = &state.window;
    match name {
        "fullscreen" => set_fullscreen(app, !state.settings().fullscreen),
        "island" => toggle_island(app),
        "exitFullscreen" => set_fullscreen(app, false),
        "alwaysOnTop" => {
            let next = update(app, |s| s.always_on_top = !s.always_on_top);
            win.set_topmost(next.always_on_top);
        }
        "windowCover" => drop(update(app, |s| s.window_cover = !s.window_cover)),
        "translation" => drop(update(app, |s| s.translation = !s.translation)),
        "roman" => drop(update(app, |s| s.roman = !s.roman)),
        "sideCover" => drop(update(app, |s| s.side_cover = !s.side_cover)),
        // 封面旁邊的箭頭，收放目前這個模式的
        "foldCover" => drop(update(app, |s| match s.fullscreen {
            true => s.side_cover = !s.side_cover,
            false => s.window_cover = !s.window_cover,
        })),
        // 占滿螢幕時滑鼠穿透會點到看不見的視窗
        "lock" if state.settings().fullscreen => {}
        "lock" => {
            let next = update(app, |s| s.locked = !s.locked);
            // 解鎖是為了要操作，藏著或被蓋住就叫出來
            if !next.locked && !win.is_front() {
                state.show();
                refresh_tray(app);
            }
        }
        "visible" => {
            // 沒有置頂時可能被其他視窗蓋住，這時是要叫出來
            if win.is_front() {
                state.tell(Event::Hide);
            } else {
                state.show();
            }
            refresh_tray(app);
        }
        // 只調目前這首；畫面的執行緒才知道是哪一首
        "earlier" => state.tell(Event::Lead(Some(0.1))),
        "later" => state.tell(Event::Lead(Some(-0.1))),
        "resetLead" => state.tell(Event::Lead(None)),
        "bigger" => drop(update(app, |s| match s.mode() {
            Mode::Full => s.full_zoom = (s.full_zoom + 10).min(settings::MAX_ZOOM),
            Mode::Island => s.island_size = (s.island_size + 1).min(settings::MAX_ISLAND),
            Mode::Window => s.font_size = (s.font_size + 2).min(settings::MAX_FONT),
        })),
        "smaller" => drop(update(app, |s| match s.mode() {
            Mode::Full => s.full_zoom = (s.full_zoom - 10).max(settings::MIN_ZOOM),
            Mode::Island => s.island_size = (s.island_size - 1).max(settings::MIN_ISLAND),
            Mode::Window => s.font_size = (s.font_size - 2).max(settings::MIN_FONT),
        })),
        "nextFont" => drop(update(app, |s| {
            let fonts = preferences::FONTS;
            let at = fonts.iter().position(|(_, font)| *font == s.font);
            s.font = fonts[at.map_or(0, |i| (i + 1) % fonts.len())].1.into();
        })),
        "resetPosition" => {
            let small = state.settings().mode() == Mode::Window;
            let next = update(app, |s| {
                (s.island, s.fullscreen) = (false, false);
                match s.layout {
                    Layout::Mincho => s.mincho_window = None,
                    Layout::Classic => s.classic_window = None,
                }
            });
            if small {
                let _ = win.place(next.layout, None);
            }
            state.show();
            refresh_tray(app);
        }
        "nextMonitor" if state.settings().fullscreen => win.fill(win.next_monitor()),
        "nextMonitor" if state.settings().mode() == Mode::Island => {
            if let Some(to) = win.next_monitor() {
                let _ = win.put(to.dock());
            }
        }
        "nextMonitor" => {
            if let (Some(to), Some(now)) = (win.next_monitor(), win.bounds()) {
                let next = update(app, |s| {
                    s.set_bounds(now);
                    // 兩種版面一起移，換歌時才不會跳回原本的螢幕
                    s.mincho_window = Some(to.bring(Layout::Mincho, s.mincho_window));
                    s.classic_window = Some(to.bring(Layout::Classic, s.classic_window));
                });
                let _ = win.place(next.layout, next.bounds());
            }
        }
        "autostart" => {
            if let Err(e) = autostart::set(!autostart::enabled()) {
                eprintln!("無法更改自動啟動：{e}");
            }
            refresh_tray(app);
        }
        "nextVersion" => state.tell(Event::NextVersion),
        "reload" => state.tell(Event::Reload),
        "findLyrics" => finder::open(app.clone()),
        "update" => update::check_now(app.clone()),
        "settings" => preferences::open(app.clone()),
        "whatsNew" => update::show_notes(app.clone()),
        "quit" => app.exit(0),
        _ => {}
    }
}

/// 系統匣選單和設定視窗送來的識別碼：指令的名稱，或「設定=值」
pub(crate) fn on_menu(app: &AppHandle, id: &str) {
    let Some((key, value)) = id.split_once('=') else {
        return run_command(app, id);
    };
    let mut known = false;
    update(app, |s| {
        let state = app.state::<App>();
        let mut hsl = lock(&state.preferences.hsl);
        known = preferences::choose(s, &mut hsl, key, value);
    });
    if !known {
        eprintln!("不認得的設定：{id}");
    }
}

// ---------- 啟動 ----------

/// 第一次執行時，沿用舊的 Electron 版的設定與「換歌詞」紀錄
fn import_old_version(dir: &Path) {
    let Some(old) = dir.parent().map(|p| p.join("spotify-lyrics-overlay")) else {
        return;
    };
    for name in ["settings.json", "choices.json"] {
        let (from, to) = (old.join(name), dir.join(name));
        if from.is_file() && !to.exists() && fs::create_dir_all(dir).is_ok() {
            let _ = fs::copy(from, to);
        }
    }
}

/// 安裝畫面選的語言（crates/setup 寫的），讀過就刪掉，之後以設定為準
fn installer_language(dir: &Path) -> Option<String> {
    let file = dir.join("language");
    let language = fs::read_to_string(&file).ok()?;
    let _ = fs::remove_file(file);
    let known = lang::LANGS.iter().any(|l| l.0 == language);
    known.then_some(language)
}

/// 拖曳視窗時每秒會有很多次更新，停下來 0.4 秒後才寫檔
fn spawn_saver(app: AppHandle, changes: mpsc::Receiver<()>) {
    std::thread::spawn(move || {
        while changes.recv().is_ok() {
            while changes.recv_timeout(Duration::from_millis(400)).is_ok() {}
            app.state::<App>().save_now();
        }
    });
}

fn register_hotkeys(app: &AppHandle) {
    let mut taken = Vec::new();
    for (name, keys) in HOTKEYS {
        let result = app
            .global_shortcut()
            .on_shortcut(keys, move |app, _, event| {
                if event.state == ShortcutState::Pressed {
                    run_command(app, name);
                }
            });
        if let Err(e) = result {
            eprintln!("快捷鍵 {keys} 無法使用：{e}");
            taken.push(name);
        }
    }
    *lock(&app.state::<App>().taken) = taken;
}

fn create_window(app: &AppHandle, overlay: mpsc::Sender<Event>) -> windows::core::Result<Window> {
    let app = app.clone();
    Window::create(move || {
        let moves = overlay.clone();
        let saves = app.clone();
        let commands = overlay.clone();
        Handlers {
            command: Box::new(move |name| drop(commands.send(Event::Command(name)))),
            mouse: Box::new(move |mouse| drop(overlay.send(Event::Mouse(mouse)))),
            moved: Box::new(move |bounds| {
                let state = saves.state::<App>();
                // 連續切換時設定可能比視窗早變，這時還是全螢幕或靈動島的大小
                let fixed = |m: window::Monitor| bounds == m.full || bounds == m.dock();
                if !state.window.here().is_some_and(fixed) {
                    lock(&state.settings).set_bounds(bounds);
                }
                let _ = state.save.send(());
                let _ = moves.send(Event::Look);
            }),
            // Alt+F4 只是隱藏，要結束請用系統匣
            hidden: Box::new(move || refresh_tray(&app)),
        }
    })
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            app.state::<App>().show();
            refresh_tray(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let dir = app.path().app_config_dir()?;
            import_old_version(&dir);
            let saved = Settings::load(&dir.join("settings.json"));
            let version = app.package_info().version.to_string();
            // 第一次安裝不算更新
            let updated = saved.as_ref().is_some_and(|s| s.last_version != version);
            let picked = installer_language(&dir);
            let first = saved.is_none();
            let mut settings = Settings {
                last_version: version.clone(),
                ..saved.unwrap_or_default()
            };
            if let Some(language) = picked {
                settings.language = language;
            }
            lang::set(&settings.language);
            tactical::set(&settings.panels);
            if first {
                // 翻譯只有中文的，看其他語言的人多半用不到
                settings.translation = lang::now() == lang::Lang::Zh;
                // 英文直排不好讀，還沒有歌詞時先用橫式
                if lang::now() == lang::Lang::En {
                    settings.layout = Layout::Classic;
                }
            }
            let (save, changes) = mpsc::channel();
            let (overlay, events) = mpsc::channel();
            let window = create_window(&handle, overlay.clone())?;
            window.place(settings.layout, settings.bounds())?;
            window.set_topmost(settings.always_on_top);
            window.set_click_through(settings.locked);
            app.manage(App {
                dir,
                settings: Mutex::new(settings.clone()),
                report: Mutex::default(),
                taken: Mutex::default(),
                save,
                overlay: overlay.clone(),
                window: window.clone(),
                http: net::client(),
                preferences: Default::default(),
                finder: Default::default(),
            });
            spawn_saver(handle.clone(), changes);
            let _ = app.state::<App>().save.send(());
            drag::watch(window.handle);
            tray::create(&handle)?;
            register_hotkeys(&handle);
            refresh_tray(&handle);
            overlay::spawn(overlay::Setup {
                app: handle.clone(),
                window,
                settings,
                sender: overlay.clone(),
                events,
                fonts: app.path().resource_dir()?.join("fonts"),
                demo: std::env::args().any(|a| a == "--demo"),
                greeting: updated.then(|| {
                    say!(
                        "已更新到 {version}",
                        "Updated to {version}",
                        "{version} に更新しました"
                    )
                }),
            });
            let covers = overlay.clone();
            media::watch(
                move |snapshot| drop(overlay.send(Event::Media(snapshot))),
                move |cover| drop(covers.send(Event::Cover(cover))),
            );
            if !cfg!(debug_assertions) {
                update::watch(handle);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("程式啟動失敗")
        .run(|app, event| match event {
            RunEvent::Exit => app.state::<App>().save_now(),
            // 沒有 Tauri 自己的視窗，不要因此結束
            RunEvent::ExitRequested {
                code: None, api, ..
            } => api.prevent_exit(),
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_are_valid() {
        for (_, keys) in HOTKEYS {
            assert!(
                keys.parse::<tauri_plugin_global_shortcut::Shortcut>()
                    .is_ok(),
                "{keys}"
            );
        }
    }
}
