//! 檢查並安裝新版。更新檔放在 GitHub 的公開 repo，網址與公鑰在 tauri.conf.json。
//! 下載的是 crates/setup 做的安裝程式，程式結束後由它接著顯示安裝進度。

use crate::{
    render::{
        card::{Card, Look, View, CLOSE},
        lang::{self, tr, Lang},
        say,
    },
    App,
};
use std::{
    pin::pin,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{async_runtime::block_on, AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// 避免連按選單時跳出好幾張卡片
static BUSY: AtomicBool = AtomicBool::new(false);

fn changelog() -> &'static str {
    match lang::now() {
        Lang::Zh => include_str!("../../CHANGELOG.md"),
        Lang::En => include_str!("../../CHANGELOG.en.md"),
        Lang::Ja => include_str!("../../CHANGELOG.ja.md"),
    }
}

type Failure = Box<dyn std::error::Error>;

/// 開啟後檢查一次，之後每天一次；選了「稍後」的版本，這次執行期間不再問
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut later = String::new();
        std::thread::sleep(Duration::from_secs(10));
        loop {
            alone(|| {
                // 沒有網路是常態，自動檢查失敗不打擾使用者
                let update = match check(&app) {
                    Ok(update) => update,
                    Err(e) => return eprintln!("檢查更新失敗：{e}"),
                };
                let skipped = app.state::<App>().settings().skipped_version;
                if let Some(update) = update.filter(|u| u.version != skipped && u.version != later)
                {
                    if let Ok(card) = open(&app, question(&update)) {
                        offer(&app, &card, &update);
                        later = update.version;
                    }
                }
            });
            std::thread::sleep(Duration::from_secs(24 * 60 * 60));
        }
    });
}

/// 從系統匣選單檢查，沒有新版或失敗也要讓使用者知道
pub fn check_now(app: AppHandle) {
    in_background(move || {
        let card = open(
            &app,
            View {
                title: tr([
                    "正在檢查更新",
                    "Checking for updates",
                    "更新を確認しています",
                ])
                .into(),
                note: say!(
                    "目前是 {}",
                    "You have {}",
                    "現在は {}",
                    app.package_info().version
                ),
                ..Default::default()
            },
        )?;
        match check(&app) {
            Ok(Some(update)) => {
                card.show(question(&update));
                offer(&app, &card, &update);
            }
            Ok(None) => {
                card.show(View {
                    title: tr(["已經是最新版本", "You are up to date", "最新バージョンです"])
                        .into(),
                    note: say!(
                        "目前是 {}",
                        "You have {}",
                        "現在は {}",
                        app.package_info().version
                    ),
                    buttons: vec![(CLOSE, tr(["好", "OK", "OK"]))],
                    ..Default::default()
                });
                card.wait();
            }
            Err(e) => {
                card.show(View {
                    title: tr([
                        "無法檢查更新",
                        "Could not check for updates",
                        "更新を確認できませんでした",
                    ])
                    .into(),
                    note: tr([
                        "請確認網路連線後再試一次。",
                        "Check your connection and try again.",
                        "ネットワーク接続を確認して、もう一度お試しください。",
                    ])
                    .into(),
                    lines: vec![e.to_string()],
                    buttons: vec![(CLOSE, tr(["好", "OK", "OK"]))],
                    ..Default::default()
                });
                card.wait();
            }
        }
        Ok(())
    });
}

/// 目前這一版改了什麼
pub fn show_notes(app: AppHandle) {
    in_background(move || {
        let version = app.package_info().version.to_string();
        let card = open(
            &app,
            View {
                title: say!(
                    "{version} 的更新內容",
                    "What's new in {version}",
                    "{version} の更新内容"
                ),
                lines: bullets(notes_for(changelog(), &version)),
                buttons: vec![(CLOSE, tr(["好", "OK", "OK"]))],
                ..Default::default()
            },
        )?;
        card.wait();
        Ok(())
    });
}

fn alone(work: impl FnOnce()) {
    if !BUSY.swap(true, Ordering::AcqRel) {
        work();
        BUSY.store(false, Ordering::Release);
    }
}

fn in_background(work: impl FnOnce() -> Result<(), Failure> + Send + 'static) {
    std::thread::spawn(move || {
        alone(|| {
            if let Err(e) = work() {
                eprintln!("無法顯示卡片：{e}");
            }
        })
    });
}

fn open(app: &AppHandle, view: View) -> Result<Card, Failure> {
    let look = Look {
        fonts: app.path().resource_dir()?.join("fonts"),
        main: false,
    };
    Ok(Card::open(look, view)?)
}

fn check(app: &AppHandle) -> tauri_plugin_updater::Result<Option<Update>> {
    block_on(app.updater()?.check())
}

fn question(update: &Update) -> View {
    // latest.json 的 notes 是中文，其他語言另外放（scripts/release.js）
    let translated = update.raw_json[format!("notes_{}", lang::code())].as_str();
    View {
        title: say!(
            "新版本 {}",
            "Version {} is out",
            "新しいバージョン {}",
            update.version
        ),
        note: say!(
            "目前是 {}，更新後會自動重新開啟",
            "You have {}. The app reopens after updating",
            "現在は {}。更新後に自動で開き直します",
            update.current_version
        ),
        lines: bullets(translated.or(update.body.as_deref()).unwrap_or_default()),
        buttons: vec![
            ("skip", tr(["略過這版", "Skip", "スキップ"])),
            ("later", tr(["稍後", "Later", "あとで"])),
            ("now", tr(["現在更新", "Update now", "今すぐ更新"])),
        ],
        ..Default::default()
    }
}

/// 問要不要更新；要的話下載並安裝，程式會在這裡結束
fn offer(app: &AppHandle, card: &Card, update: &Update) {
    loop {
        match card.wait() {
            "now" => {}
            "skip" => {
                let version = update.version.clone();
                crate::update(app, |s| s.skipped_version = version);
                return;
            }
            _ => return,
        }
        let done = download(card, update).and_then(|file| match file {
            Some(file) => {
                // 開始安裝後程式會直接結束，所以先存設定
                app.state::<App>().save_now();
                update.install(file)
            }
            None => Ok(()),
        });
        let Err(e) = done else { return };
        card.show(View {
            title: tr([
                "更新沒有完成",
                "The update did not finish",
                "更新できませんでした",
            ])
            .into(),
            note: tr([
                "目前的版本不受影響，可以再試一次。",
                "Your current version still works. You can try again.",
                "現在のバージョンはそのまま使えます。もう一度お試しください。",
            ])
            .into(),
            lines: vec![e.to_string()],
            buttons: vec![
                ("later", tr(["稍後", "Later", "あとで"])),
                ("now", tr(["再試一次", "Try again", "もう一度"])),
            ],
            ..Default::default()
        });
    }
}

/// 回傳 None 代表使用者取消
fn download(card: &Card, update: &Update) -> tauri_plugin_updater::Result<Option<Vec<u8>>> {
    let view = |got: usize, total: Option<u64>| {
        let mega = |bytes: f64| bytes / 1_048_576.0;
        let got = got as f64;
        let note = match total {
            Some(total) => say!(
                "已下載 {:.1} / {:.1} MB",
                "{:.1} of {:.1} MB downloaded",
                "{:.1} / {:.1} MB をダウンロード済み",
                mega(got),
                mega(total as f64)
            ),
            None => say!(
                "已下載 {:.1} MB",
                "{:.1} MB downloaded",
                "{:.1} MB をダウンロード済み",
                mega(got)
            ),
        };
        View {
            title: say!(
                "正在更新到 {}",
                "Updating to {}",
                "{} に更新しています",
                update.version
            ),
            note,
            progress: Some(total.map_or(0.0, |t| (got / t.max(1) as f64) as f32)),
            buttons: vec![("cancel", tr(["取消", "Cancel", "キャンセル"]))],
            ..Default::default()
        }
    };
    card.show(view(0, None));
    let mut got = 0;
    let work = update.download(
        |bytes, total| {
            got += bytes;
            card.show(view(got, total));
        },
        || {},
    );
    block_on(async {
        let mut work = pin!(work);
        loop {
            tokio::select! {
                file = &mut work => return file.map(Some),
                _ = tokio::time::sleep(Duration::from_millis(80)) => {
                    if card.pressed().is_some() {
                        return Ok(None);
                    }
                }
            }
        }
    })
}

/// 取出 CHANGELOG.md 裡某一版的內容，寫法和 scripts/release.js 的 notesFor 相同
fn notes_for<'a>(changelog: &'a str, version: &str) -> &'a str {
    changelog
        .split("\n## ")
        .skip(1)
        .filter_map(|section| section.split_once('\n'))
        .find(|(title, _)| title.trim() == version)
        .map_or("", |(_, notes)| notes.trim())
}

/// 「- 」開頭的每一項變成一行，去掉 Markdown 的記號
fn bullets(notes: &str) -> Vec<String> {
    notes
        .lines()
        .map(|l| l.trim().trim_start_matches("- ").replace(['`', '*'], ""))
        .filter(|l| !l.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_belong_to_one_version_only() {
        let log = "# 更新紀錄\r\n\r\n## 1.10.0\r\n\r\n- 按 `T` 換字\r\n- 第二項\r\n\r\n## 1.1.0\r\n\r\n- 舊的\r\n";
        assert_eq!(bullets(notes_for(log, "1.10.0")), ["按 T 換字", "第二項"]);
        assert_eq!(bullets(notes_for(log, "1.1.0")), ["舊的"]);
        assert!(bullets(notes_for(log, "1.1")).is_empty());
    }
}
