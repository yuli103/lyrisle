//! 安裝程式：自己畫的畫面，實際安裝交給包在裡面的 NSIS 安裝檔，在背後安靜執行。
//! 捷徑、解除安裝和登錄資料都由它處理。
//! 還裝著改名前的版本時，裝好新的才移除舊的（見 old.rs）。
//!
//! 程式自動更新時也是執行這個檔案，會帶 /UPDATE，這時不用問，直接安裝。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod old;

use old::Old;
use render::{
    card::{Card, Look, View, CLOSE},
    lang::{self, tr, LANGS},
    say, tactical,
};
use std::{
    fs, io,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    time::Duration,
};
use windows::Win32::{
    Foundation::HANDLE,
    System::Threading::{GetProcessIoCounters, CREATE_NO_WINDOW, IO_COUNTERS},
};

const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.exe"));
const PAYLOAD_NAME: &str = "install.exe";
/// 畫面用的字型，只含安裝程式裡出現的字；由 scripts/fonts.py 產生
const FONTS: [(&str, &[u8]); 5] = [
    ("title.ttf", include_bytes!("../title.ttf")),
    ("title-ja.ttf", include_bytes!("../title-ja.ttf")),
    ("signal.ttf", include_bytes!("../signal.ttf")),
    ("signal-tc.ttf", include_bytes!("../signal-tc.ttf")),
    ("signal-ja.ttf", include_bytes!("../signal-ja.ttf")),
];
/// 程式放設定的資料夾，名字是 tauri.conf.json 的 identifier
const SETTINGS: &str = "dev.yl.lyrics-teleprompter";
const VERSION: &str = env!("APP_VERSION");

fn main() {
    let update = is_update(std::env::args().skip(1));
    let settings = std::env::var_os("APPDATA").map(|dir| Path::new(&dir).join(SETTINGS));
    let saved = settings.as_deref().and_then(saved_language);
    lang::set(saved.as_deref().unwrap_or("auto"));
    // 第一次安裝用預設的樣子，更新時照程式裡選的
    let panels = settings.as_deref().and_then(|s| saved_value(s, "panels"));
    tactical::set(panels.as_deref().unwrap_or_default());
    let folder = match unpack() {
        Ok(folder) => folder,
        Err(e) => return eprintln!("無法建立暫存資料夾：{e}"),
    };
    // 更新時的工作目錄是舊版的資料夾，占著就刪不掉
    let _ = std::env::set_current_dir(std::env::temp_dir());
    let look = Look {
        fonts: folder.clone(),
        main: true,
    };
    match Card::open(look, if update { busy(true, 0.0) } else { ready() }) {
        Ok(card) => run(&card, &folder, settings.as_deref(), update),
        // 畫不出來也要能安裝，改用原本的安裝畫面
        Err(e) => {
            eprintln!("無法顯示安裝畫面：{e}");
            if let Err(e) = install_plainly(&folder, update) {
                eprintln!("安裝沒有完成：{e}");
            }
        }
    }
    clean(&folder);
}

fn run(card: &Card, folder: &Path, settings: Option<&Path>, update: bool) {
    let mut picked = None;
    while !update {
        match card.wait() {
            CLOSE => return,
            "install" => break,
            language => {
                lang::set(language);
                picked = Some(language);
                card.show(ready());
            }
        }
    }
    // 沒有改就不寫，已經裝過的照原本的設定
    if let (Some(language), Some(settings)) = (picked, settings) {
        if let Err(e) = remember(settings, language) {
            eprintln!("選的語言沒有存下來：{e}");
        }
    }
    let old_left = loop {
        let e = match install(card, folder, update) {
            Ok(removed) => break !removed,
            Err(e) => e,
        };
        card.show(View {
            title: tr(["安裝沒有完成", "Installation did not finish", "インストールできませんでした"]).into(),
            note: tr(["請確認詞島已經結束、硬碟還有空間，再試一次。", "Make sure Lyrisle is closed and the disk has free space, then try again.", "Lyrisle が終了していることと、ディスクの空き容量を確認して、もう一度お試しください。"]).into(),
            lines: vec![e.to_string()],
            buttons: vec![(CLOSE, tr(["關閉", "Off", "オフ"])), ("again", tr(["再試一次", "Try again", "もう一度"]))],
            ..Default::default()
        });
        // 安裝時按的 Esc 不算數
        while card.pressed().is_some() {}
        if card.wait() == CLOSE {
            return;
        }
    };
    if old_left {
        card.show(View {
            title: tr(["裝好了", "All set", "インストール完了"]).into(),
            note: tr(["改名前的版本沒有移除，請到 Windows 的「已安裝的應用程式」移除 Lyrics Teleprompter。", "The version from before the rename is still there. Remove Lyrics Teleprompter in Installed apps in Windows Settings.", "名前が変わる前のバージョンが残っています。Windows の「インストールされているアプリ」で Lyrics Teleprompter を削除してください。"])
                .into(),
            buttons: vec![(CLOSE, tr(["關閉", "Off", "オフ"]))],
            ..Default::default()
        });
        while card.pressed().is_some() {}
        card.wait();
    } else if !update {
        // 歌詞視窗這時已經開了，稍微停一下再退場
        card.show(done());
        std::thread::sleep(Duration::from_millis(3200));
    }
}

/// 裝過的話，用程式裡選的語言
fn saved_language(settings: &Path) -> Option<String> {
    saved_value(settings, "language")
}

fn saved_value(settings: &Path, key: &str) -> Option<String> {
    let text = fs::read_to_string(settings.join("settings.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(value[key].as_str()?.to_string())
}

/// 程式開啟時會讀這個檔案，讀完就刪掉。不直接改 settings.json，
/// 因為舊版可能還開著，會把它蓋掉
fn remember(settings: &Path, language: &str) -> io::Result<()> {
    fs::create_dir_all(settings)?;
    fs::write(settings.join("language"), language)
}

fn hero(note: &str) -> View {
    View {
        title: tr(["詞島", "Lyrisle", "Lyrisle"]).into(),
        note: note.into(),
        hero: true,
        ..Default::default()
    }
}

fn ready() -> View {
    View {
        chosen: Some(lang::code()),
        buttons: LANGS
            .iter()
            .map(|l| (l.0, l.1))
            .chain([("install", tr(["安裝", "Install", "インストール"]))])
            .collect(),
        ..hero(&say!(
            "版本 {VERSION}",
            "Version {VERSION}",
            "バージョン {VERSION}"
        ))
    }
}

fn busy(update: bool, progress: f32) -> View {
    let title = if update {
        say!(
            "正在更新到 {VERSION}",
            "Updating to {VERSION}",
            "{VERSION} に更新しています"
        )
    } else {
        tr(["詞島", "Lyrisle", "Lyrisle"]).into()
    };
    View {
        title,
        progress: Some(progress),
        hero: !update,
        ..hero(tr([
            "正在安裝，好了會自動開啟",
            "Installing. The app opens when it is ready",
            "インストールしています。終わると自動で開きます",
        ]))
    }
}

fn done() -> View {
    View {
        title: tr(["裝好了", "All set", "インストール完了"]).into(),
        ..hero(tr([
            "用 Spotify 或 YouTube Music 播歌就會出現歌詞，其他設定在系統匣",
            "Play a song on Spotify or YouTube Music to see its lyrics. Settings are in the tray",
            "Spotify か YouTube Music で曲を再生すると歌詞が出ます。設定は通知領域から",
        ]))
    }
}

fn is_update(mut args: impl Iterator<Item = String>) -> bool {
    // /ARGS 後面是要轉交給程式的參數，不是給安裝程式的
    args.by_ref()
        .take_while(|a| a != "/ARGS")
        .any(|a| a == "/UPDATE")
}

/// 執行檔的內容放在自己的暫存資料夾，結束時刪掉
fn unpack() -> io::Result<PathBuf> {
    let folder = std::env::temp_dir().join(format!("lyrisle-{}", std::process::id()));
    // 已經存在的資料夾可能是別人放的，不能沿用
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir(&folder)?;
    for (name, font) in FONTS {
        fs::write(folder.join(name), font)?;
    }
    Ok(folder)
}

/// 字型可能還被系統占用而刪不掉，所以先刪佔空間的安裝檔
fn clean(folder: &Path) {
    let _ = fs::remove_file(folder.join(PAYLOAD_NAME));
    let _ = fs::remove_dir_all(folder);
}

fn write_payload(folder: &Path) -> io::Result<PathBuf> {
    if PAYLOAD.is_empty() {
        return Err(io::Error::other(tr([
            "這個檔案裡沒有包含程式",
            "This file does not contain the app",
            "このファイルにはアプリが含まれていません",
        ])));
    }
    let file = folder.join(PAYLOAD_NAME);
    fs::write(&file, PAYLOAD)?;
    Ok(file)
}

/// 給 NSIS 安裝檔的參數。/D= 一定要在最後，而且有空白也不能加引號
fn arguments(update: bool, old: Option<&Old>) -> String {
    match old {
        // 舊版還開著，等移除後再啟動新的；沒有 /UPDATE 才會建立開始功能表的捷徑
        Some(old) => match &old.target {
            Some(target) => format!("/S /D={}", target.display()),
            None => "/S".into(),
        },
        // 安靜安裝，裝好後開啟程式；更新時不重建使用者刪掉的桌面捷徑
        None if update => "/S /R /UPDATE".into(),
        None => "/S /R".into(),
    }
}

/// 畫不出安裝畫面時用
fn install_plainly(folder: &Path, update: bool) -> io::Result<()> {
    let file = write_payload(folder)?;
    let old = old::find();
    let mode = match (&old, update) {
        (Some(_), _) => arguments(update, old.as_ref()),
        (None, true) => "/P /R /UPDATE".into(),
        (None, false) => String::new(),
    };
    old::replace(old.as_ref(), || {
        let status = Command::new(file).raw_arg(mode).status()?;
        check(status)
    })
    .map(|_| ())
}

fn check(status: ExitStatus) -> io::Result<()> {
    if status.success() {
        return Ok(());
    }
    let code = status.code().unwrap_or_default();
    Err(io::Error::other(say!(
        "安裝檔回報錯誤，代碼 {code}",
        "The installer reported error {code}",
        "インストーラーがエラー {code} を返しました"
    )))
}

/// 回傳改名前的版本是不是已經不在了
fn install(card: &Card, folder: &Path, update: bool) -> io::Result<bool> {
    card.show(busy(update, 0.0));
    let file = write_payload(folder)?;
    let old = old::find();
    let done = old::replace(old.as_ref(), || {
        run_payload(card, &file, arguments(update, old.as_ref()), update)
    })?;
    card.show(busy(update, 1.0));
    std::thread::sleep(Duration::from_millis(500)); // 讓最後一個字亮完
    Ok(done)
}

fn run_payload(card: &Card, file: &Path, arguments: String, update: bool) -> io::Result<()> {
    let mut command = Command::new(file);
    command.raw_arg(arguments);
    let mut child = command.creation_flags(CREATE_NO_WINDOW.0).spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            return check(status);
        }
        let mut io = IO_COUNTERS::default();
        let handle = HANDLE(child.as_raw_handle());
        if unsafe { GetProcessIoCounters(handle, &mut io) }.is_ok() {
            card.show(busy(update, progress(io.WriteTransferCount)));
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

/// 安靜安裝不會回報進度，改看它寫了多少資料。
/// 內容會先解壓縮到暫存檔再複製過去，所以大約是解開後大小的兩倍
fn progress(written: u64) -> f32 {
    let total = env!("UNPACKED").parse::<f32>().unwrap_or(1.0) * 2.0;
    (written as f32 / total).min(0.95)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_updater_installs_without_asking() {
        let is_update = |args: &[&str]| super::is_update(args.iter().map(|a| a.to_string()));
        assert!(!is_update(&[]));
        // 1.3.0 送來的參數，以及程式自己的參數裡碰巧有同樣的字
        assert!(is_update(&["/P", "/UPDATE", "/R", "/ARGS"]));
        assert!(!is_update(&["/ARGS", "/UPDATE"]));
    }

    #[test]
    fn a_reinstall_keeps_the_language_chosen_in_the_app() {
        let folder = std::env::temp_dir().join(format!("lyrisle-lang-{}", std::process::id()));
        assert_eq!(saved_language(&folder), None);
        remember(&folder, "ja").unwrap(); // 第一次安裝時資料夾還不存在
        assert_eq!(fs::read_to_string(folder.join("language")).unwrap(), "ja");
        fs::write(folder.join("settings.json"), r#"{ "font": "kai" }"#).unwrap();
        assert_eq!(saved_language(&folder), None); // 1.7.0 以前沒有這個設定
        fs::write(folder.join("settings.json"), r#"{ "language": "en" }"#).unwrap();
        assert_eq!(saved_language(&folder).as_deref(), Some("en"));
        assert_eq!(saved_value(&folder, "panels"), None); // 還沒有這個設定的版本
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_folder_comes_last_and_without_quotes() {
        // NSIS 會把 /D= 後面全部當成路徑，引號也算進去
        let old = |target: Option<&str>| Old {
            target: target.map(PathBuf::from),
            ..Default::default()
        };
        let folder = r"D:\我的 程式\Lyrisle";
        let line = arguments(true, Some(&old(Some(folder))));
        assert_eq!(line, format!("/S /D={folder}"));
        // 新版已經裝過就用它原本的位置
        assert_eq!(arguments(true, Some(&old(None))), "/S");
        assert_eq!(arguments(true, None), "/S /R /UPDATE");
        assert_eq!(arguments(false, None), "/S /R");
    }

    /// 會真的跳出一張卡片一下子，所以平常不跑：
    /// cargo test -p setup nothing_is_left -- --ignored
    #[test]
    #[ignore]
    fn nothing_is_left_behind() {
        let folder = unpack().unwrap();
        fs::write(folder.join(PAYLOAD_NAME), [0; 16]).unwrap();
        let look = Look {
            fonts: folder.clone(),
            main: false,
        };
        let card = Card::open(look, ready()).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        drop(card);
        clean(&folder);
        assert!(!folder.join(PAYLOAD_NAME).exists());
        assert!(!folder.exists(), "字型還被占用");
    }

    #[test]
    fn progress_never_claims_to_be_finished() {
        // 是否裝好只看安裝檔的結果
        assert_eq!(progress(0), 0.0);
        assert!(progress(u64::MAX) < 1.0);
    }
}
