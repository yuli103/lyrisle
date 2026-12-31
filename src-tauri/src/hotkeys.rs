//! 全域快捷鍵：有哪些、使用者改成什麼，以及向系統登記。

use crate::{lock, run_command, settings::Settings, App};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// 動作、預設的按鍵、中英日的名稱
pub const HOTKEYS: [(&str, &str, [&str; 3]); 8] = [
    (
        "fullscreen",
        "Ctrl+Alt+F",
        ["全螢幕", "Full screen", "全画面"],
    ),
    ("island", "Ctrl+Alt+I", ["靈動島", "Island", "アイランド"]),
    (
        "lock",
        "Ctrl+Alt+L",
        ["鎖定／解鎖", "Lock or unlock", "ロック／解除"],
    ),
    (
        "visible",
        "Ctrl+Alt+H",
        ["顯示／隱藏", "Show or hide", "表示／非表示"],
    ),
    (
        "bigger",
        "Ctrl+Alt+=",
        ["字放大", "Larger text", "文字を大きく"],
    ),
    (
        "smaller",
        "Ctrl+Alt+-",
        ["字縮小", "Smaller text", "文字を小さく"],
    ),
    (
        "earlier",
        "Ctrl+Alt+.",
        ["歌詞提前", "Lyrics earlier", "歌詞を早く"],
    ),
    (
        "later",
        "Ctrl+Alt+,",
        ["歌詞延後", "Lyrics later", "歌詞を遅く"],
    ),
];

/// 這個動作現在的按鍵，關掉的是空字串
pub fn keys<'a>(s: &'a Settings, name: &str) -> &'a str {
    let standard = HOTKEYS.iter().find(|h| h.0 == name).map_or("", |h| h.1);
    s.hotkeys.get(name).map_or(standard, String::as_str)
}

/// 換成新的按鍵，空字串是關掉。按鍵原本給別的動作用時，那個動作會關掉。
/// 不認得的動作或按鍵回傳 false
pub fn set(s: &mut Settings, name: &str, new: &str) -> bool {
    let known = HOTKEYS.iter().any(|h| h.0 == name);
    if !known || !(new.is_empty() || new.parse::<Shortcut>().is_ok()) {
        return false;
    }
    for (other, ..) in HOTKEYS {
        if other != name && !new.is_empty() && keys(s, other) == new {
            put(s, other, "");
        }
    }
    put(s, name, new);
    true
}

/// 和預設一樣的不用記，之後預設改了才會跟著
fn put(s: &mut Settings, name: &str, new: &str) {
    if HOTKEYS.iter().any(|h| h.0 == name && h.1 == new) {
        s.hotkeys.remove(name);
    } else {
        s.hotkeys.insert(name.into(), new.into());
    }
}

/// 照設定重新登記全部的快捷鍵，記下被其他程式占用的
pub fn register(app: &AppHandle) {
    pause(app);
    let state = app.state::<App>();
    let settings = state.settings();
    let mut taken = Vec::new();
    for (name, ..) in HOTKEYS {
        let keys = keys(&settings, name);
        if keys.is_empty() {
            continue;
        }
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
    *lock(&state.taken) = taken;
}

/// 使用者正在按新的組合，先放開全部的，不然按到現有的會直接執行
pub fn pause(app: &AppHandle) {
    if let Err(e) = app.global_shortcut().unregister_all() {
        eprintln!("快捷鍵取消不了：{e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_different() {
        let s = Settings::default();
        for (i, (name, standard, _)) in HOTKEYS.iter().enumerate() {
            assert!(standard.parse::<Shortcut>().is_ok(), "{standard}");
            assert_eq!(keys(&s, name), *standard);
            assert!(HOTKEYS[..i].iter().all(|h| h.1 != *standard));
        }
    }

    #[test]
    fn changed_keys_are_remembered_and_never_shared() {
        let mut s = Settings::default();
        assert!(set(&mut s, "lock", "Ctrl+Shift+F9"));
        assert_eq!(keys(&s, "lock"), "Ctrl+Shift+F9");
        // 搶走全螢幕的，全螢幕就關掉
        assert!(set(&mut s, "lock", "Ctrl+Alt+F"));
        assert_eq!(
            (keys(&s, "lock"), keys(&s, "fullscreen")),
            ("Ctrl+Alt+F", "")
        );
        // 兩個都關掉不算重複
        assert!(set(&mut s, "island", ""));
        assert_eq!(keys(&s, "fullscreen"), "");
        // 改回預設就不用記
        assert!(set(&mut s, "lock", "Ctrl+Alt+L"));
        assert!(set(&mut s, "fullscreen", "Ctrl+Alt+F"));
        assert!(set(&mut s, "island", "Ctrl+Alt+I"));
        assert_eq!(s, Settings::default());
        // 壞掉的不能存進去
        assert!(!set(&mut s, "lock", "Ctrl+Alt+沒有這個鍵"));
        assert!(!set(&mut s, "quit", "Ctrl+Alt+Q"));
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn every_key_the_panel_can_send_is_understood() {
        for code in 0..=255 {
            if let Some(key) = crate::render::panel::key_name(code) {
                assert!(
                    format!("Ctrl+Alt+{key}").parse::<Shortcut>().is_ok(),
                    "{key}"
                );
            }
        }
    }
}
