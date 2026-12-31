//! 「換歌詞」視窗：換下一份、手動搜尋 LRCLIB，或匯入自己的 LRC 檔。
//! 視窗本身在 render/panel.rs，搜尋和讀檔在 crates/lyrics；選好的歌詞交給畫面的執行緒記住。

use crate::{
    net,
    overlay::{Event, Report},
    render::{
        lang::tr,
        panel::{Choice, Control, Item, Panel, Row, Tab, View},
        say,
    },
    App,
};
use lyrics::{
    lrclib::{self, Found},
    matching::{clean_title, first_artist},
    own, tracker, Track,
};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};
use tauri::{async_runtime, AppHandle, Manager};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::HWND,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST,
            FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH,
        },
    },
};

#[derive(Default)]
pub struct Finder {
    panel: Mutex<Option<Panel>>,
    search: Mutex<Search>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Progress {
    #[default]
    Idle,
    Busy,
    Done,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Import {
    Done(usize),
    /// 沒有時間標記，或根本不是歌詞
    Useless,
    Unreadable,
}

/// 視窗裡的內容，跟著正在播的歌換
#[derive(Default)]
struct Search {
    track: Option<Track>,
    title: String,
    artist: String,
    progress: Progress,
    found: Vec<Found>,
    /// 第幾次搜尋；換歌或又搜尋一次後，還沒回來的結果就不要了
    round: u64,
    import: Option<Import>,
}

impl Search {
    /// 換歌了就重新開始；只是長度晚到的話不算換歌
    fn follow(&mut self, track: Option<&Track>) {
        let key = |t: Option<&Track>| t.map(tracker::key);
        if key(self.track.as_ref()) != key(track) {
            let (title, artist) = seeds(track);
            *self = Self {
                title,
                artist,
                round: self.round + 1,
                ..Default::default()
            };
        }
        self.track = track.cloned();
    }

    fn key(&self) -> Option<String> {
        self.track.as_ref().map(tracker::key)
    }
}

/// 一開始幫忙填好的歌名和歌手
fn seeds(track: Option<&Track>) -> (String, String) {
    track.map_or_else(Default::default, |t| {
        (clean_title(&t.title), first_artist(&t.artist))
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// 打開視窗並先搜尋一次；已經開著就移到最前面
pub fn open(app: AppHandle) {
    std::thread::spawn(move || {
        // 選檔案的對話框需要
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let state = app.state::<App>();
        let picks = {
            let mut panel = lock(&state.finder.panel);
            if let Some(panel) = panel.as_ref().filter(|p| p.alive()) {
                return panel.front();
            }
            let fonts = match app.path().resource_dir() {
                Ok(dir) => dir.join("fonts"),
                Err(e) => return eprintln!("找不到字型資料夾：{e}"),
            };
            *lock(&state.finder.search) = Search::default();
            match Panel::open(fonts, current(&app)) {
                Ok((opened, picks)) => {
                    *panel = Some(opened);
                    picks
                }
                Err(e) => return eprintln!("無法顯示找歌詞的視窗：{e}"),
            }
        };
        search(&app);
        while let Ok(id) = picks.recv() {
            act(&app, &id);
        }
    });
}

/// 換歌或換了歌詞，視窗跟著更新
pub fn refresh(app: &AppHandle) {
    let state = app.state::<App>();
    let panel = lock(&state.finder.panel);
    if let Some(panel) = panel.as_ref().filter(|p| p.alive()) {
        panel.show(current(app));
    }
}

fn current(app: &AppHandle) -> View {
    let state = app.state::<App>();
    let report = state.report();
    let mut search = lock(&state.finder.search);
    search.follow(report.track.as_ref());
    view(&search, &report)
}

fn act(app: &AppHandle, id: &str) {
    let state = app.state::<App>();
    match id.split_once('=') {
        Some(("title", words)) => lock(&state.finder.search).title = words.into(),
        Some(("artist", words)) => lock(&state.finder.search).artist = words.into(),
        Some(("pick", id)) => {
            let search = lock(&state.finder.search);
            let found = search.found.iter().find(|f| f.own.id == id);
            if let (Some(key), Some(found)) = (search.key(), found) {
                state.tell(Event::Own(key, Some(Box::new(found.own.clone()))));
            }
        }
        _ => match id {
            "search" => search(app),
            "import" => import(app),
            "nextVersion" | "reload" => crate::run_command(app, id),
            "automatic" => {
                let mut search = lock(&state.finder.search);
                search.import = None;
                if let Some(key) = search.key() {
                    state.tell(Event::Own(key, None));
                }
            }
            _ => eprintln!("不認得的動作：{id}"),
        },
    }
}

fn search(app: &AppHandle) {
    let state = app.state::<App>();
    let (title, artist, duration, round) = {
        let mut search = lock(&state.finder.search);
        if search.title.trim().is_empty() && search.artist.trim().is_empty() {
            return;
        }
        search.round += 1;
        search.progress = Progress::Busy;
        search.found.clear();
        let duration = search.track.as_ref().map_or(0.0, |t| t.duration);
        (
            search.title.clone(),
            search.artist.clone(),
            duration,
            search.round,
        )
    };
    refresh(app);
    let (app, client) = (app.clone(), state.http.clone());
    async_runtime::spawn(async move {
        let get = |url: String| {
            let client = client.clone();
            async move { net::get(&client, &url).await }
        };
        let found = lrclib::find(&title, &artist, duration, get).await;
        {
            let state = app.state::<App>();
            let mut search = lock(&state.finder.search);
            if search.round != round {
                return;
            }
            (search.found, search.progress) = match found {
                Ok(found) => (found, Progress::Done),
                Err(e) => {
                    eprintln!("手動搜尋失敗：{e}");
                    (Vec::new(), Progress::Failed)
                }
            };
        }
        refresh(&app);
    });
}

fn import(app: &AppHandle) {
    let state = app.state::<App>();
    // 選檔案的時候可能會換歌，先記下是哪一首
    let Some(key) = lock(&state.finder.search).key() else {
        return;
    };
    let owner = lock(&state.finder.panel).as_ref().map(Panel::hwnd);
    let file = match ask_file(owner) {
        Ok(Some(file)) => file,
        Ok(None) => return,
        Err(e) => return eprintln!("無法選檔案：{e}"),
    };
    let result = match read(&file) {
        Ok(Some(own)) => {
            let count = own.lines.iter().filter(|l| !l.text.is_empty()).count();
            state.tell(Event::Own(key.clone(), Some(Box::new(own))));
            Import::Done(count)
        }
        Ok(None) => Import::Useless,
        Err(e) => {
            eprintln!("讀不到歌詞檔：{e}");
            Import::Unreadable
        }
    };
    {
        let mut search = lock(&state.finder.search);
        if search.key() == Some(key) {
            search.import = Some(result);
        }
    }
    refresh(app);
}

fn read(file: &Path) -> std::io::Result<Option<own::Own>> {
    if std::fs::metadata(file)?.len() > own::MAX_BYTES {
        return Ok(None);
    }
    Ok(own::import(&std::fs::read(file)?))
}

/// 系統的選檔案對話框；按取消的話是 None
fn ask_file(owner: Option<isize>) -> windows::core::Result<Option<PathBuf>> {
    let name = HSTRING::from(tr(["LRC 歌詞", "LRC lyrics", "LRC 歌詞"]));
    let kinds = [COMDLG_FILTERSPEC {
        pszName: PCWSTR(name.as_ptr()),
        pszSpec: w!("*.lrc;*.txt"),
    }];
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
        dialog.SetFileTypes(&kinds)?;
        // 按取消也算錯誤，和真的失敗分不出來時都當成取消
        if dialog.Show(owner.map(|h| HWND(h as _))).is_err() {
            return Ok(None);
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let file = path.to_hstring().to_os_string().into();
        CoTaskMemFree(Some(path.0 as _));
        Ok(Some(file))
    }
}

// ---------- 內容 ----------

fn clock(seconds: f64) -> String {
    let all = seconds.round() as u64;
    format!("{}:{:02}", all / 60, all % 60)
}

fn row(found: &Found, shown: &str) -> Row {
    let mut about = vec![found.artist.clone()];
    if found.duration > 0.0 {
        about.push(clock(found.duration));
    }
    if lrclib::has_words(&found.own.lines) {
        about.push(tr(["逐字", "Word by word", "文字ごと"]).into());
    }
    // 歌名一樣時，看第一句最快認得出來
    let first = found.own.lines.iter().find(|l| !l.text.is_empty());
    about.extend(first.map(|l| l.text.clone()));
    about.retain(|part| !part.is_empty());
    Row {
        title: found.title.clone(),
        note: about.join("　"),
        id: format!("pick={}", found.own.id),
        on: found.own.id == shown,
    }
}

fn view(search: &Search, report: &Report) -> View {
    let item = |label: &str, note: &str, control| Item {
        label: label.into(),
        note: note.into(),
        control,
    };
    let button = |label: &str, id: &str| {
        Control::Options(vec![Choice {
            label: label.into(),
            id: id.into(),
            ..Default::default()
        }])
    };
    let field = |key: &str, value: String| Control::Field {
        key: key.into(),
        value,
        enter: "search".into(),
    };
    let (title, artist) = seeds(search.track.as_ref());
    let song = match &report.song {
        Some(song) => say!("正在播：{song}", "Now playing: {song}", "再生中：{song}"),
        None => tr([
            "先播放一首歌，才能換它的歌詞。",
            "Play a song first, then choose its lyrics.",
            "先に曲を再生してから、歌詞を選んでください。",
        ])
        .into(),
    };
    let count = search.found.len();
    let progress = match search.progress {
        Progress::Idle => String::new(),
        Progress::Busy => tr(["搜尋中…", "Searching…", "検索中…"]).into(),
        Progress::Failed => tr([
            "連不上歌詞服務，請稍後再試。",
            "Cannot reach the lyrics service. Try again later.",
            "歌詞サービスに接続できません。あとでもう一度お試しください。",
        ])
        .into(),
        Progress::Done if count == 0 => tr([
            "找不到有時間的歌詞。試試只留歌名，或換一種寫法。",
            "No synced lyrics found. Try only the title, or another spelling.",
            "同期歌詞が見つかりません。曲名だけにするか、別の表記でお試しください。",
        ])
        .into(),
        Progress::Done => say!(
            "找到 {count} 份。選一份馬上套用，並記住這首歌的選擇。",
            "{count} found. Pick one to use it now and remember it for this song.",
            "{count} 件見つかりました。選ぶとすぐに使い、この曲用に記憶します。"
        ),
    };
    // 選過或匯入過，才有東西可以改回來
    let back = || {
        report.own.then(|| {
            item(
                tr(["自己選的歌詞", "Your choice", "選んだ歌詞"]),
                "",
                button(
                    tr([
                        "移除，改回自動",
                        "Remove and go back to automatic",
                        "取り消して自動に戻す",
                    ]),
                    "automatic",
                ),
            )
        })
    };
    let which = match (report.count, report.index) {
        (0, _) => tr([
            "還沒有找到歌詞。",
            "No lyrics yet.",
            "まだ歌詞がありません。",
        ])
        .into(),
        (n, Some(i)) if i < n => say!(
            "自動找到 {n} 份，現在是第 {} 份。會記住你選的。",
            "Showing {} of {n}. Your choice is remembered.",
            "{n} 件のうち {} 件目です。選んだものは記憶します。",
            i + 1
        ),
        (n, _) if report.own => say!(
            "自動找到 {n} 份，現在用的是你自己選的。",
            "{n} found automatically. Showing the one you chose.",
            "自動で {n} 件見つかりました。今は自分で選んだものです。"
        ),
        (n, _) => say!(
            "自動找到 {n} 份，現在都沒有顯示。",
            "{n} found, none shown right now.",
            "{n} 件見つかりましたが、今は表示していません。"
        ),
    };
    let action = |label: &str, id: &str| Choice {
        label: label.into(),
        id: id.into(),
        ..Default::default()
    };
    let mut quick = Vec::new();
    if report.count > 0 {
        quick.push(action(
            tr(["換下一份", "Try the next one", "次の候補に替える"]),
            "nextVersion",
        ));
    }
    if report.song.is_some() {
        quick.push(action(tr(["重新搜尋", "Search again", "再検索"]), "reload"));
    }
    let mut manual = vec![
        item(
            tr(["自動找到的", "Found for you", "自動の候補"]),
            &which,
            Control::Options(quick),
        ),
        item(tr(["歌名", "Title", "曲名"]), &song, field("title", title)),
        item(
            tr(["歌手", "Artist", "アーティスト"]),
            "",
            field("artist", artist),
        ),
        item(
            "",
            &progress,
            button(tr(["搜尋", "Search", "検索"]), "search"),
        ),
    ];
    manual.extend(back());
    if count > 0 {
        let rows = search.found.iter().map(|f| row(f, &report.id));
        manual.push(item("", "", Control::Rows(rows.collect())));
    }

    let hint = match search.import {
        Some(Import::Done(count)) => say!(
            "已經套用，共 {count} 句。原本的檔案刪掉也沒關係。",
            "Done, {count} lines. You can delete the original file.",
            "読み込みました（{count} 行）。元のファイルは削除してもかまいません。"
        ),
        Some(Import::Useless) => tr([
            "這個檔案裡沒有 [00:12.34] 這樣的時間標記，不能同步顯示。",
            "This file has no time tags like [00:12.34], so it cannot be synced.",
            "[00:12.34] のような時刻がないファイルなので、同期表示できません。",
        ])
        .into(),
        Some(Import::Unreadable) => tr([
            "讀不到這個檔案。",
            "This file could not be read.",
            "このファイルを読み込めませんでした。",
        ])
        .into(),
        None => tr([
            "套用到正在播的這首歌，並一直記住。同一個時間有兩行時，第二行當成翻譯。",
            "Used for the song that is playing and remembered. When two lines share a time, the second is treated as the translation.",
            "再生中の曲に使い、記憶します。同じ時刻に 2 行あるときは、2 行目を訳として扱います。",
        ])
        .into(),
    };
    let mut files = vec![item(
        tr(["LRC 檔", "LRC file", "LRC ファイル"]),
        &format!("{song}\n{hint}"),
        button(
            tr(["選擇檔案", "Choose a file", "ファイルを選ぶ"]),
            "import",
        ),
    )];
    files.extend(back());

    let tab = |name: &str, items| Tab {
        name: name.into(),
        items,
    };
    View {
        title: tr(["換歌詞", "Change lyrics", "歌詞を変更"]).into(),
        tabs: vec![
            tab(tr(["選歌詞", "Choose", "選ぶ"]), manual),
            tab(tr(["匯入", "Import", "読み込み"]), files),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lyrics::{own::Own, Line, Word};

    fn track(title: &str, duration: f64) -> Track {
        Track {
            title: title.into(),
            artist: "示範歌手, 另一位".into(),
            duration,
            ..Default::default()
        }
    }

    fn found(id: i64, title: &str) -> Found {
        let words = (id == 1).then(|| {
            vec![Word {
                time: 1.0,
                end: 2.0,
                text: "示範的第一句歌詞".into(),
            }]
        });
        Found {
            own: Own {
                id: format!("lrclib:{id}"),
                imported: false,
                lines: vec![Line {
                    time: 1.0,
                    text: "示範的第一句歌詞".into(),
                    words,
                    ..Default::default()
                }],
            },
            title: title.into(),
            artist: "示範歌手".into(),
            duration: 200.0 + id as f64,
        }
    }

    fn report(track: &Track) -> Report {
        Report {
            song: Some(format!("{} – {}", track.title, track.artist)),
            track: Some(track.clone()),
            id: "lrclib:1".into(),
            index: Some(0),
            count: 3,
            own: true,
            ..Default::default()
        }
    }

    #[test]
    fn the_search_follows_the_song_that_is_playing() {
        let mut s = Search::default();
        s.follow(Some(&track("歌 (Remastered 2011)", 0.0)));
        assert_eq!((s.title.as_str(), s.artist.as_str()), ("歌", "示範歌手"));
        // 長度晚到不算換歌，打到一半的字要留著
        s.title = "別的寫法".into();
        s.found = vec![found(1, "甲")];
        let round = s.round;
        s.follow(Some(&track("歌 (Remastered 2011)", 200.0)));
        assert_eq!((s.title.as_str(), s.found.len()), ("別的寫法", 1));
        assert_eq!(s.track.as_ref().unwrap().duration, 200.0);
        // 換歌後，上一首還沒回來的結果不能拿來用
        s.follow(Some(&track("下一首", 200.0)));
        assert_eq!((s.title.as_str(), s.found.len()), ("下一首", 0));
        assert!(s.round > round);
        s.follow(None);
        assert_eq!((s.key(), s.title.as_str()), (None, ""));
    }

    #[test]
    fn previews_of_the_finder() {
        use crate::render::{lang, painter::label_style, panel::sample_picture, testing::*};
        let bench = &mut Bench::new();
        let song = track("示範曲", 200.0);
        for (code, _, _) in lang::LANGS {
            lang::set(code);
            let mut s = Search::default();
            s.follow(Some(&song));
            s.progress = Progress::Done;
            s.found = (1..5)
                .map(|i| found(i, &format!("示範曲 {i}")))
                .chain([found(9, &"很長的歌名".repeat(20))])
                .collect();
            s.import = Some(Import::Useless);
            let view = view(&s, &report(&song));
            let shown = view.tabs[0].items.last().unwrap();
            let Control::Rows(rows) = &shown.control else {
                panic!("清單要在最後");
            };
            assert_eq!(rows.iter().filter(|r| r.on).count(), 1);
            for item in view.tabs.iter().flat_map(|t| &t.items) {
                let style = label_style(f32::MAX);
                let width = bench.painter.text.measure(&item.label, &style).unwrap().0;
                assert!(width * 14.0 / 13.0 < 118.0, "{code} {}", item.label);
            }
            for tab in 0..2 {
                let picture = sample_picture(&bench.painter.text, view.clone(), tab, 1.5);
                let photo = back(picture.size, |x, y| {
                    let v = |f: f32| ((x * f + y * 0.03).sin() * 60.0 + 90.0) as u8;
                    [v(0.013), v(0.015), v(0.012)]
                });
                bench.look(&photo, picture.size);
                let name = format!("finder-{code}-{tab}");
                save(&name, picture.size, &bench.render(&photo, &picture));
            }
        }
    }
}
