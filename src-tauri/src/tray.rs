//! 系統匣的圖示和右鍵選單。只放常用的，其他設定在設定視窗（preferences.rs）。

use crate::{
    overlay::Report,
    render::{
        lang::tr,
        menu::{self, Row, View},
        say,
    },
    settings::{Mode, Settings},
    window, App, HOTKEYS,
};
use tauri::{
    image::Image,
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;

/// 系統匣的圖示很小，用照尺寸畫的那張，不拿大圖縮小
fn sized(dpi: u32) -> &'static [u8] {
    match dpi {
        0..=96 => include_bytes!("../icons/16x16.png"),
        97..=120 => include_bytes!("../icons/20x20.png"),
        121..=144 => include_bytes!("../icons/24x24.png"),
        _ => include_bytes!("../icons/32x32.png"),
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<TrayIcon> {
    let mut builder = TrayIconBuilder::with_id("main");
    if let Ok(icon) = Image::from_bytes(sized(unsafe { GetDpiForSystem() })) {
        builder = builder.icon(icon);
    }
    builder
        .on_tray_icon_event(|tray, event| {
            let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                ..
            } = event
            else {
                return;
            };
            match button {
                MouseButton::Left => crate::run_command(tray.app_handle(), "lock"),
                MouseButton::Right => open(tray.app_handle().clone()),
                _ => {}
            }
        })
        .build(app)
}

/// 選單開著時會等使用者選，所以在自己的執行緒上
fn open(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<App>();
        let view = menu(
            &state.settings(),
            &state.report(),
            &state.taken_hotkeys(),
            state.window.visible(),
            window::monitor_count() > 1,
        );
        let fonts = match app.path().resource_dir() {
            Ok(dir) => dir.join("fonts"),
            Err(e) => return eprintln!("找不到字型資料夾：{e}"),
        };
        match menu::ask(fonts, view) {
            Ok(Some(id)) => crate::run_command(&app, id),
            Ok(None) => {}
            Err(e) => eprintln!("無法顯示選單：{e}"),
        }
    });
}

/// 滑鼠移到圖示上時顯示歌名
pub fn refresh(app: &AppHandle) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id("main") else {
        return Ok(());
    };
    let status = app.state::<App>().report();
    let song = playing(&status);
    let tip = say!("詞島\n{song}", "Lyrisle\n{song}", "Lyrisle\n{song}");
    tray.set_tooltip(Some(shorten(&tip, 120)))
}

fn playing(status: &Report) -> &str {
    status.song.as_deref().unwrap_or(tr([
        "沒有播放中的歌曲",
        "Nothing is playing",
        "再生中の曲はありません",
    ]))
}

/// 快捷鍵；被其他程式占用時直接說明
pub fn hotkey(id: &str, taken: &[&str]) -> String {
    let keys = HOTKEYS
        .iter()
        .find(|(name, _)| *name == id)
        .map_or("", |(_, keys)| keys);
    if taken.contains(&id) {
        say!(
            "{keys} 被其他程式占用",
            "{keys} (used by another app)",
            "{keys}（ほかのアプリが使用中）"
        )
    } else {
        keys.to_string()
    }
}

fn menu(s: &Settings, status: &Report, taken: &[&str], visible: bool, screens: bool) -> View {
    let row = |id: &'static str, label: &str| Row {
        id,
        label: label.into(),
        ..Default::default()
    };
    let keyed = |id: &'static str, label: [&'static str; 3]| Row {
        keys: hotkey(id, taken),
        ..row(id, tr(label))
    };
    let full = if s.fullscreen {
        ["離開全螢幕", "Leave full screen", "全画面を終了"]
    } else {
        ["全螢幕", "Full screen", "全画面"]
    };
    let island = if s.mode() == Mode::Island {
        [
            "回到歌詞視窗",
            "Back to the lyrics window",
            "歌詞ウィンドウに戻す",
        ]
    } else {
        ["靈動島", "Island", "アイランド表示"]
    };
    let lock = if s.locked {
        ["解鎖", "Unlock", "ロックを解除"]
    } else {
        [
            "鎖定，滑鼠穿透",
            "Lock and click through",
            "ロックしてクリックを通す",
        ]
    };
    let show = if !s.always_on_top {
        // 可能正被其他視窗蓋住，看不出來現在算不算顯示
        [
            "顯示或隱藏歌詞",
            "Show or hide lyrics",
            "歌詞を表示／非表示",
        ]
    } else if visible {
        ["隱藏歌詞", "Hide lyrics", "歌詞を隠す"]
    } else {
        ["顯示歌詞", "Show lyrics", "歌詞を表示"]
    };
    let next = say!(
        "換一份歌詞{}",
        "Change lyrics{}",
        "歌詞を変更{}",
        version_label(status)
    );
    View {
        title: playing(status).into(),
        rows: vec![
            Row {
                line: true,
                ..keyed("fullscreen", full)
            },
            keyed("island", island),
            Row {
                off: s.fullscreen,
                ..keyed("lock", lock)
            },
            keyed("visible", show),
            Row {
                line: true,
                off: status.count == 0,
                ..row("nextVersion", &next)
            },
            Row {
                off: status.song.is_none(),
                ..row(
                    "reload",
                    tr(["重新搜尋歌詞", "Search again", "歌詞を再検索"]),
                )
            },
            Row {
                off: status.song.is_none(),
                ..row(
                    "findLyrics",
                    tr([
                        "手動搜尋或匯入歌詞",
                        "Find or import lyrics",
                        "歌詞を探す／読み込む",
                    ]),
                )
            },
            Row {
                line: true,
                off: !screens,
                ..row(
                    "nextMonitor",
                    tr(["移到另一個螢幕", "Move to another screen", "別の画面に移動"]),
                )
            },
            row("settings", tr(["設定", "Settings", "設定"])),
            row("quit", tr(["結束", "Quit", "終了"])),
        ],
    }
}

fn version_label(s: &Report) -> String {
    match s.count {
        0 => String::new(),
        n => match s.index {
            Some(i) if i < n => say!("（{}/{n}）", " ({}/{n})", "（{}/{n}）", i + 1),
            _ => say!("（共 {n} 份）", " ({n} found)", "（全 {n} 件）"),
        },
    }
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.into();
    }
    text.chars().take(max - 1).chain(['…']).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_drawn_at_its_own_size() {
        for (dpi, size) in [(96, 16), (120, 20), (144, 24), (192, 32)] {
            let icon = Image::from_bytes(super::sized(dpi)).unwrap();
            assert_eq!((icon.width(), icon.height()), (size, size));
        }
    }

    #[test]
    fn previews_of_the_menu() {
        use crate::render::{
            lang, tactical,
            testing::{back, save, Bench},
        };
        let bench = &mut Bench::new();
        let status = Report {
            song: Some("示範曲 – Demo".into()),
            index: Some(0),
            count: 3,
            ..Default::default()
        };
        for (code, _, _) in lang::LANGS {
            lang::set(code);
            let view = menu(&Settings::default(), &status, &["island"], true, false);
            for style in ["tactical", "soft", "glass"] {
                tactical::set(style);
                let picture = menu::sample_picture(&bench.painter.text, &view, 0, 1.25);
                let photo = back(picture.size, |x, y| {
                    let v = |f: f32| ((x * f + y * 0.03).sin() * 100.0 + 128.0) as u8;
                    [v(0.03), v(0.05), v(0.02)]
                });
                bench.look(&photo, picture.size);
                let name = match style {
                    "tactical" => format!("menu-{code}"),
                    _ => format!("menu-{style}-{code}"),
                };
                save(&name, picture.size, &bench.render(&photo, &picture));
            }
        }
    }

    #[test]
    fn labels() {
        let s = |index, count| Report {
            index,
            count,
            ..Default::default()
        };
        assert_eq!(version_label(&s(Some(0), 3)), "（1/3）");
        assert_eq!(version_label(&s(Some(3), 3)), "（共 3 份）");
        assert_eq!(version_label(&s(None, 2)), "（共 2 份）");
        assert_eq!(version_label(&s(None, 0)), "");
        assert_eq!(shorten("一二三四", 3), "一二…");
        assert_eq!(hotkey("lock", &["lock"]), "Ctrl+Alt+L 被其他程式占用");
    }
}
