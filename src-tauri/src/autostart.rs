//! 開機時自動啟動。狀態直接讀登錄檔，使用者在工作管理員改過也會正確。

use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
        RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
    },
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// 在工作管理員停用時，Windows 記在這裡，上面那筆仍然留著
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
/// 和 tauri.conf.json 的 productName 相同，解除安裝時才會一起刪掉
const NAME: PCWSTR = w!("Lyrisle");

pub fn enabled() -> bool {
    let listed = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    };
    listed.is_ok() && !blocked(&approval())
}

pub fn set(on: bool) -> Result<()> {
    unsafe {
        if !on {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME).ok();
        }
        let exe = std::env::current_exe()?;
        let command = HSTRING::from(format!("\"{}\"", exe.display()));
        // 長度要包含結尾的 0
        let bytes = (command.len() as u32 + 1) * 2;
        let text = command.as_ptr().cast();
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(text), bytes).ok()?;
        // 沒有被停用過就沒有這筆
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
    }
    Ok(())
}

fn approval() -> Vec<u8> {
    let mut data = vec![0u8; 64];
    let mut size = data.len() as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            NAME,
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    data.truncate(if found.is_ok() { size as usize } else { 0 });
    data
}

/// 第一個位元組是奇數代表使用者停用了
fn blocked(approval: &[u8]) -> bool {
    approval.first().is_some_and(|b| b & 1 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_off_in_task_manager_counts_as_off() {
        // 否則選單打著勾，開機卻不會啟動
        assert!(!blocked(&[]));
        assert!(!blocked(&[2, 0, 0, 0]));
        assert!(blocked(&[3, 0, 0, 0, 1, 2, 3, 4]));
    }
}
