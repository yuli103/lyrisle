//! 1.7.0 以前叫 Lyrics Teleprompter。NSIS 用產品名稱當登錄機碼、資料夾和捷徑的名字，
//! 改名後會被當成另一個程式，所以要自己把舊的換掉。設定的資料夾沒有改名，不用搬。

use render::lang::tr;
use std::{
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::HSTRING,
    Win32::{
        System::{
            Com::CoTaskMemFree,
            Registry::{
                RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_BINARY,
                REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
            },
            Threading::CREATE_NO_WINDOW,
        },
        UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath, KF_FLAG_DEFAULT},
    },
};

const OLD: &str = "Lyrics Teleprompter";
const NEW: &str = "Lyrisle";
const EXE: &str = "lyrisle.exe";
const ROOT: &str = r"Software\Microsoft\Windows\CurrentVersion";

/// 還裝著的舊版
#[derive(Debug, Default)]
pub struct Old {
    pub folder: PathBuf,
    /// 新版要裝到哪裡；新版已經裝過就是 None，沿用它的位置
    pub target: Option<PathBuf>,
    /// 桌面上有捷徑
    pub desktop: bool,
    pub startup: Startup,
}

/// 開機時自動啟動的狀態
#[derive(Debug, Default, PartialEq)]
pub struct Startup {
    on: bool,
    /// 使用者在工作管理員停用過的紀錄
    approval: Vec<u8>,
}

pub fn find() -> Option<Old> {
    let folder = installed(ROOT, OLD).filter(|f| f.join("uninstall.exe").is_file())?;
    Some(Old {
        target: target(&folder, installed(ROOT, NEW).is_some()),
        desktop: [OLD, NEW]
            .iter()
            .any(|n| shortcut(n).is_some_and(|f| f.exists())),
        startup: startup(ROOT, OLD),
        folder,
    })
}

fn missing() -> io::Error {
    io::Error::other(tr([
        "找不到裝好的程式",
        "The installed app could not be found",
        "インストールしたアプリが見つかりません",
    ]))
}

/// 裝在舊版的旁邊；舊版可能在使用者自己選的地方
fn target(old: &Path, installed: bool) -> Option<PathBuf> {
    (!installed).then(|| old.with_file_name(NEW))
}

/// 新版確定裝好了才移除舊的，失敗時使用者至少還有舊的能用。回傳舊版是不是已經不在了
pub fn replace(old: Option<&Old>, install: impl FnOnce() -> io::Result<()>) -> io::Result<bool> {
    install()?;
    let Some(old) = old else { return Ok(true) };
    let folder = installed(ROOT, NEW).ok_or_else(missing)?;
    let exe = folder.join(EXE);
    if !exe.is_file() {
        return Err(missing());
    }
    let removed = remove(&old.folder);
    // 移除舊版時會一起刪掉它的開機啟動，所以之後才寫新的
    if let Err(e) = carry(ROOT, &old.startup, &exe) {
        eprintln!("開機啟動沒有搬過來：{e}");
    }
    if !old.desktop {
        shortcut(NEW).map(fs::remove_file);
    }
    Command::new(&exe).current_dir(&folder).spawn()?;
    Ok(removed)
}

/// 安靜地移除，不會刪設定。舊版還開著的話，解除安裝程式會先關掉它
fn remove(folder: &Path) -> bool {
    let file = folder.join("uninstall.exe");
    let status = Command::new(&file)
        // 有 _?= 才會等到真的刪完，但它就刪不掉自己；和 /D= 一樣不能加引號
        .raw_arg(format!("/S _?={}", folder.display()))
        .creation_flags(CREATE_NO_WINDOW.0)
        .status();
    let gone =
        status.is_ok_and(|s| s.success()) && !folder.join("lyrics-teleprompter.exe").exists();
    if gone {
        let _ = fs::remove_file(file);
        // 裡面還有別的檔案就會失敗，剛好留著
        let _ = fs::remove_dir(folder);
    }
    gone
}

fn shortcut(name: &str) -> Option<PathBuf> {
    // 桌面可能搬到 OneDrive，不能自己猜位置
    let desktop = unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        path?
    };
    Some(Path::new(&desktop).join(format!("{name}.lnk")))
}

/// 程式裝在哪個資料夾
fn installed(root: &str, name: &str) -> Option<PathBuf> {
    let file = text(&format!(r"{root}\Uninstall\{name}"), "UninstallString")?;
    let folder = Path::new(file.trim_matches('"')).parent()?;
    folder.is_absolute().then(|| folder.into())
}

fn startup(root: &str, name: &str) -> Startup {
    Startup {
        on: text(&format!(r"{root}\Run"), name).is_some(),
        approval: read(&approved(root), name, false).unwrap_or_default(),
    }
}

fn approved(root: &str) -> String {
    format!(r"{root}\Explorer\StartupApproved\Run")
}

/// 換成新的名字和位置，舊的不留
fn carry(root: &str, startup: &Startup, exe: &Path) -> windows::core::Result<()> {
    let run = format!(r"{root}\Run");
    if startup.on {
        let command = format!("\"{}\"\0", exe.display());
        let bytes: Vec<u8> = command.encode_utf16().flat_map(u16::to_le_bytes).collect();
        write(&run, NEW, REG_SZ, &bytes)?;
        if !startup.approval.is_empty() {
            write(&approved(root), NEW, REG_BINARY, &startup.approval)?;
        }
    }
    for key in [run, approved(root)] {
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &h(&key), &h(OLD)) };
    }
    Ok(())
}

fn h(text: &str) -> HSTRING {
    text.into()
}

fn text(key: &str, name: &str) -> Option<String> {
    let bytes = read(key, name, true)?;
    let wide: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    Some(
        String::from_utf16_lossy(&wide)
            .trim_end_matches('\0')
            .into(),
    )
}

fn read(key: &str, name: &str, text: bool) -> Option<Vec<u8>> {
    let kind = if text {
        RRF_RT_REG_SZ
    } else {
        RRF_RT_REG_BINARY
    };
    let (key, name) = (h(key), h(name));
    let get = |data, size: &mut u32| unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, &name, kind, None, data, Some(size)).ok()
    };
    let mut size = 0;
    get(None, &mut size).ok()?;
    let mut data = vec![0u8; size as usize];
    get(Some(data.as_mut_ptr().cast()), &mut size).ok()?;
    data.truncate(size as usize);
    Some(data)
}

fn write(key: &str, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> windows::core::Result<()> {
    let (data, size) = (data.as_ptr().cast(), data.len() as u32);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &h(key),
            &h(name),
            kind.0,
            Some(data),
            size,
        )
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteTreeW;

    /// 測試用的登錄位置，結束時刪掉
    struct Sandbox(String);

    impl Sandbox {
        fn new(name: &str) -> Self {
            Self(format!(
                r"Software\lyrisle-test-{}-{name}",
                std::process::id()
            ))
        }

        fn put(&self, key: &str, name: &str, value: &str) {
            let bytes: Vec<u8> = format!("{value}\0")
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            write(&format!(r"{}\{key}", self.0), name, REG_SZ, &bytes).unwrap();
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &h(&self.0)) };
        }
    }

    #[test]
    fn the_new_version_goes_next_to_the_old_one() {
        // 選過安裝位置的人，更新後不該跑到別的磁碟
        let root = Sandbox::new("place");
        assert_eq!(installed(&root.0, OLD), None);
        for folder in [
            r"C:\Users\someone\AppData\Local",
            r"D:\tools",
            r"D:\我的 程式\歌詞",
        ] {
            let file = format!("\"{folder}\\{OLD}\\uninstall.exe\"");
            root.put(&format!(r"Uninstall\{OLD}"), "UninstallString", &file);
            let old = installed(&root.0, OLD).unwrap();
            assert_eq!(old, Path::new(folder).join(OLD));
            assert_eq!(target(&old, false), Some(Path::new(folder).join(NEW)));
            // 已經裝過新版就不能再裝一份到別的地方
            assert_eq!(target(&old, true), None);
        }
    }

    #[test]
    fn a_failed_install_leaves_the_old_version_alone() {
        let folder = std::env::temp_dir().join(format!("lyrisle-old-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("lyrics-teleprompter.exe"), "舊版").unwrap();
        let old = Old {
            folder: folder.clone(),
            desktop: true,
            ..Default::default()
        };
        let result = replace(Some(&old), || Err(io::Error::other("硬碟滿了")));
        let kept = folder.join("lyrics-teleprompter.exe").exists();
        fs::remove_dir_all(folder).unwrap();
        assert!(result.is_err() && kept);
        // 沒有舊版時不用做別的事
        assert!(replace(None, || Ok(())).unwrap());
    }

    #[test]
    fn starting_with_windows_stays_as_the_user_left_it() {
        let exe = Path::new(r"D:\我的 程式\Lyrisle\lyrisle.exe");
        for (name, on, approval) in [
            ("on", true, vec![]),
            ("off", false, vec![]),
            // 在工作管理員停用過，更新後不能自己又打開
            ("blocked", true, vec![3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]),
        ] {
            let root = Sandbox::new(name);
            if on {
                root.put("Run", OLD, r#""D:\old\lyrics-teleprompter.exe""#);
            }
            if !approval.is_empty() {
                write(&approved(&root.0), OLD, REG_BINARY, &approval).unwrap();
            }
            let before = startup(&root.0, OLD);
            assert_eq!(before, Startup { on, approval });
            carry(&root.0, &before, exe).unwrap();
            assert_eq!(startup(&root.0, NEW), before, "{name}");
            assert_eq!(startup(&root.0, OLD), Startup::default(), "{name}");
            let command = text(&format!(r"{}\Run", root.0), NEW);
            assert_eq!(command, on.then(|| format!("\"{}\"", exe.display())));
        }
    }
}
