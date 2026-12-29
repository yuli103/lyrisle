//! 每一條規則為什麼存在。數值是否和 JavaScript 版相同由 parity.rs 負責。

use lyrics::{
    chinese::localize,
    lrclib::{collect, has_words, inspect, parse_lrc, rank, Item},
    lyricsfile,
    matching::*,
    run,
    search::arrange,
    timing::*,
    tracker::{Snapshot, Tracker},
    ttml,
    web::tidy,
    wordlyrics::*,
    Line, Reply, Track, Version, Word,
};
use std::cell::{Cell, RefCell};

fn texts(list: &[&str]) -> Vec<Line> {
    let line = |t: &&str| Line {
        text: t.to_string(),
        ..Default::default()
    };
    list.iter().map(line).collect()
}

fn word(time: f64, end: f64, text: &str) -> Word {
    Word {
        time,
        end,
        text: text.into(),
    }
}

// ---------- 直式或橫式 ----------
#[test]
fn chinese_with_a_little_kana_is_not_japanese() {
    // 誤判的話視窗會跳到直式的位置
    assert!(is_japanese(&texts(&[
        "Oh yeah, let it go",
        "夜を越えて行け"
    ])));
    assert!(!is_japanese(&texts(&[
        "夜燈一盞一盞亮起來",
        "我の心慢慢變輕",
        "讓指尖先找到下一個和弦"
    ])));
    assert!(!is_japanese(&texts(&["把沒寫完的句子・留給明天"])));
    assert!(!is_japanese(&texts(&["바람이 분다"])));
    assert!(!is_japanese(&[]));
}

#[test]
fn japanese_with_english_words_is_horizontal() {
    // 直排時英文會橫躺；單一字母不影響閱讀
    assert!(is_vertical(&texts(&["窓の外に小さな風が吹く"])));
    assert!(is_vertical(&texts(&["プランAでいこう"])));
    assert!(!is_vertical(&texts(&["窓の外に小さな風が吹く", "Oh yeah"])));
    assert!(!is_vertical(&texts(&["窓の外に ＧＯ しよう"])));
    assert!(!is_vertical(&texts(&["夜燈一盞一盞亮起來"])));
}

// ---------- 是不是同一首 ----------
#[test]
fn titles_match_across_spellings_but_not_across_songs() {
    for (a, b) in [
        ("夜空 (Night Sky)", "夜空"),
        ("夜空 (Night Sky)", "night sky"),
        ("簡單的歌", "简单的歌"),
        ("什麼都不說", "什么都不说"),
        ("Song - Remastered 2011", "song"),
        ("Ｈｅｌｌｏ！", "Hello"),
        ("!!!", "!!!"),
        ("Alpha (Acoustic)", "Alpha"),
    ] {
        assert!(same_title(a, b), "{a} = {b}");
    }
    for (a, b) in [
        ("Alpha (Acoustic)", "Beta (Acoustic)"),
        ("Story (Part 1)", "Story (Part 2)"),
        ("夜空", "夜空之下"),
        ("Intro - A", "Intro - B"),
        ("巨人の肩 - Prototype", "鉄道の夕 - Prototype"),
    ] {
        assert!(!same_title(a, b), "{a} ≠ {b}");
    }
}

#[test]
fn artists_match_whole_names_only() {
    for (a, b) in [
        ("周杰倫", "周杰伦"),
        ("Queen, David Bowie", "Queen"),
        ("米津玄師", "米津玄師 Kenshi Yonezu"),
        ("Kenshi Yonezu", "米津玄師 (Kenshi Yonezu)"),
        ("Beatles", "The Beatles"),
    ] {
        assert!(same_artist(a, b), "{a} = {b}");
    }
    for (a, b) in [
        ("Ado", "Avocado Boys"),
        ("Adele", "Lionel Richie"),
        ("IU", "Triumph"),
        ("嵐", "五十嵐"),
    ] {
        assert!(!same_artist(a, b), "{a} ≠ {b}");
    }
}

#[test]
fn live_only_counts_as_a_note() {
    assert_ne!(variant("歌 (Live)"), variant("歌"));
    assert_eq!(variant("Live Forever"), variant("Forever"));
}

// ---------- 選哪一份 ----------
const TAILS: [&str; 5] = [
    "一起走過的路",
    "還記得那場雨",
    "慢慢變成回憶",
    "留在心裡面",
    "再見了昨天",
];

fn verse(prefix: &str) -> Vec<String> {
    TAILS.iter().map(|t| format!("{prefix}{t}")).collect()
}

fn lrc(texts: &[String]) -> Option<String> {
    let rows = texts.iter().enumerate();
    Some(
        rows.map(|(i, t)| format!("[00:{}.00]{t}\n", 10 + i * 4))
            .collect(),
    )
}

thread_local!(static NEXT: Cell<i64> = const { Cell::new(1) });

fn item(change: impl FnOnce(&mut Item)) -> Item {
    let mut item = Item {
        id: NEXT.replace(NEXT.get() + 1),
        track_name: Some("夜空".into()),
        artist_name: Some("歌手".into()),
        duration: Some(200.0),
        synced_lyrics: lrc(&verse("甲")),
        ..Default::default()
    };
    change(&mut item);
    item
}

fn track(title: &str, artist: &str) -> Track {
    Track {
        title: title.into(),
        artist: artist.into(),
        album: String::new(),
        duration: 200.0,
    }
}

fn entries(items: &[Item], track: &Track) -> Vec<Version> {
    items
        .iter()
        .filter_map(|i| inspect(i, track, false))
        .collect()
}

/// 自動採用的那一份的第一句
fn best(items: &[Item], track: &Track) -> Option<String> {
    let ranked = rank(&entries(items, track));
    ranked
        .best
        .then(|| ranked.versions[0].lines[0].text.clone())
}

const RIGHT: &str = "甲一起走過的路";

#[test]
fn another_artist_is_offered_but_never_chosen() {
    let ranked = rank(&entries(
        &[item(|i| i.artist_name = Some("Lionel Richie".into()))],
        &track("夜空", "Adele"),
    ));
    assert!(!ranked.best);
    assert_eq!(ranked.versions.len(), 1);
}

#[test]
fn the_majority_beats_a_single_wrong_upload() {
    let items = [
        item(|i| i.synced_lyrics = lrc(&verse("錯"))), // 長度最準，但內容和別人都不同
        item(|i| i.duration = Some(201.0)),
        item(|i| i.duration = Some(202.0)),
    ];
    assert_eq!(best(&items, &track("夜空", "歌手")).unwrap(), RIGHT);
}

#[test]
fn original_script_beats_romaji() {
    let romaji = [
        "yoru no sora",
        "hoshi ga ochiru",
        "kimi no koe",
        "asa made matsu",
    ];
    let romaji = || item(|i| i.synced_lyrics = lrc(&romaji.map(String::from)));
    let items = [
        romaji(),
        romaji(),
        romaji(),
        item(|i| i.duration = Some(202.0)),
    ];
    assert_eq!(best(&items, &track("夜空", "歌手")).unwrap(), RIGHT);
}

#[test]
fn a_possible_alias_needs_two_agreeing_uploads() {
    let t = track("夜空", "Kashu");
    let rival = item(|i| {
        i.artist_name = Some("別人".into());
        i.synced_lyrics = lrc(&verse("乙"));
    });
    assert_eq!(best(&[item(|_| ())], &t), None);
    assert!(best(&[item(|_| ()), item(|_| ())], &t).is_some());
    assert_eq!(best(&[item(|_| ()), rival, item(|_| ())], &t), None);
}

#[test]
fn other_languages_and_recordings_are_not_chosen() {
    let t = track("夜空", "歌手");
    let named = |name: &str, duration| {
        item(|i| {
            i.track_name = Some(name.into());
            i.duration = Some(duration);
        })
    };
    let english = rank(&entries(&[named("夜空 (English Ver.)", 200.0)], &t));
    assert!(!english.best);
    assert_eq!(english.versions.len(), 1); // 仍可手動挑
    assert!(best(
        &[named("夜空 - 英文版", 200.0)],
        &track("夜空 (English Version)", "歌手")
    )
    .is_some());
    assert_eq!(best(&[named("夜空", 260.0)], &t), None);
    assert_eq!(best(&[named("夜空 (Live)", 203.0)], &t), None);
}

// ---------- 查 LRCLIB ----------
fn body(items: &[Item]) -> String {
    let one = |i: &Item| {
        serde_json::json!({
            "id": i.id, "trackName": i.track_name, "artistName": i.artist_name, "duration": i.duration,
            "instrumental": i.instrumental, "syncedLyrics": i.synced_lyrics, "lyricsfile": i.lyricsfile,
        })
    };
    serde_json::Value::from_iter(items.iter().map(one)).to_string()
}

#[test]
fn an_exact_hit_is_still_checked_against_the_search() {
    let wrong = item(|i| i.synced_lyrics = lrc(&verse("錯")));
    let all = body(&[
        wrong.clone(),
        item(|_| ()),
        item(|i| i.duration = Some(201.0)),
    ]);
    let one = body(&[wrong]);
    let early = RefCell::new(String::new());
    let get = |url: String| {
        let text = if url.contains("/get?") {
            one[1..one.len() - 1].into()
        } else {
            all.clone()
        };
        async move { Ok(Reply { status: 200, text }) }
    };
    let first = |v: &Version| *early.borrow_mut() = v.lines[0].text.clone();
    let found = arrange(
        &run(collect(&track("夜空", "歌手"), get, first)).unwrap(),
        &[],
    );
    assert_eq!(*early.borrow(), "錯一起走過的路"); // 先顯示，不讓人等
    assert!(found.found);
    assert_eq!(found.versions[0].lines[0].text, RIGHT);
    assert_eq!(found.versions.len(), 2); // 重複的併在一起，錯的那份留著可手動選
}

#[test]
fn not_found_differs_from_a_broken_server() {
    let ask = |get: u16, search: u16| {
        let get = move |url: String| async move {
            let status = if url.contains("/get?") { get } else { search };
            Ok(Reply {
                status,
                text: "[]".into(),
            })
        };
        run(collect(&track("夜空", "歌手"), get, |_| ()))
    };
    assert_eq!(ask(404, 200), Ok(vec![]));
    assert!(ask(503, 503).unwrap_err().contains("503"));
}

#[test]
fn one_malformed_item_does_not_hide_the_others() {
    let good = body(&[item(|_| ())]);
    let text = format!("[{{\"id\":\"x\"}},{}", &good[1..]);
    let get = |url: String| {
        let status = if url.contains("/get?") { 404 } else { 200 };
        let text = text.clone();
        async move { Ok(Reply { status, text }) }
    };
    assert_eq!(
        run(collect(&track("夜空", "歌手"), get, |_| ()))
            .unwrap()
            .len(),
        1
    );
}

// ---------- AMLL ----------
fn timed(texts: &[String], from: f64) -> Vec<Line> {
    let line = |(i, t): (usize, &String)| {
        let time = from + i as f64 * 4.0;
        Line {
            time,
            end: Some(time + 3.0),
            text: t.clone(),
            words: Some(vec![word(time, time + 3.0, t)]),
            ..Default::default()
        }
    };
    texts.iter().enumerate().map(line).collect()
}

#[test]
fn notes_stay_with_their_line_and_never_mix_into_the_lyrics() {
    let song = ttml::parse(
        r#"<tt><body><div>
        <p begin="1" end="3"><span begin="1" end="3">窓の外</span><span ttm:role="x-translation" xml:lang="zh-CN">窗外的风</span><span ttm:role="x-roman">mado no soto</span><span ttm:role="x-bg"><span begin="2" end="3">ああ</span><span ttm:role="x-translation" xml:lang="zh-CN">啊啊</span></span></p>
        <p begin="5" end="7"><span begin="5" end="7">静かな夜</span><span xml:lang="en" ttm:role="x-translation">quiet night</span></p>
        <p begin="9" end="11"><span begin="9" end="11">またね</span><span ttm:role="x-translation" xml:lang="zh-Hans">//</span></p>
        </div></body></tt>"#,
    );
    assert_eq!(song[0].text, "窓の外"); // 比對歌詞只看這裡
    assert_eq!(song[0].translation.as_deref(), Some("窗外的風"));
    assert_eq!(song[0].roman.as_deref(), Some("mado no soto"));
    assert_eq!(song[1].translation, None); // 只收中文
    assert_eq!(song[2].translation, None); // 代替符號不是翻譯
                                           // 校正時間、轉繁體、補逐字之後都還在
    let (done, _) = finish(&localize(shift(&song, 0.5)), 20.0);
    let done: Vec<_> = done.iter().filter(|l| !l.rest).collect();
    assert_eq!(done[0].translation, song[0].translation);
    assert_eq!(done[0].roman, song[0].roman);
}

#[test]
fn amll_wins_when_it_fits_and_loses_to_stronger_evidence() {
    let list = entries(
        &[item(|_| ()), item(|i| i.duration = Some(201.0))],
        &track("夜空", "歌手"),
    );
    let fits = arrange(&list, &[amll("x", true, timed(&verse("甲"), 12.0))]);
    assert_eq!(fits.versions[0].source, "AMLL");
    assert_eq!(fits.versions[0].lines[0].time, 10.0); // 照 LRCLIB 的時間校正

    let other = [amll("x", true, timed(&verse("乙"), 10.0))];
    assert_eq!(arrange(&list, &other).versions[0].source, "LRCLIB");
    assert_eq!(arrange(&list[..1], &other).versions[0].source, "AMLL");
    assert!(!arrange(&[], &[amll("x", false, timed(&verse("乙"), 10.0))]).found);
}

#[test]
fn shifting_keeps_a_missing_end_missing() {
    let line = Line {
        time: 1.0,
        text: "a".into(),
        ..Default::default()
    };
    assert_eq!(shift(&[line], 2.0)[0].end, None);
}

#[test]
fn a_different_recording_is_rejected_by_its_timing() {
    let song = |f: fn(f64) -> f64| -> Vec<Line> {
        (0..8)
            .map(|i| Line {
                time: f(i as f64),
                text: format!("第{i}句歌詞"),
                ..Default::default()
            })
            .collect()
    };
    let base = song(|i| 10.0 + i * 5.0);
    assert_eq!(compare(&base, &song(|i| 10.3 + i * 5.0)), Fit::Shift(0.0)); // 小誤差以逐字版為準
    assert_eq!(compare(&base, &song(|i| 12.0 + i * 5.0)), Fit::Shift(2.0));
    assert_eq!(compare(&base, &song(|i| 10.0 + i * 7.0)), Fit::No);
}

fn row(file: &str, title: &str, artist: &str) -> String {
    format!(
        r#"{{"metadata":[["musicName",["{title}"]],["artists",["{artist}"]]],"rawLyricFile":"{file}"}}"#
    )
}

fn index() -> String {
    [
        row("a.ttml", "简单的歌", "周某"),
        row("b.ttml", "简单的歌 (Live)", "周某"),
        row("c.ttml", "夜の歌", "歌い手"),
        "壞掉的一行".into(),
        row("../x.ttml", "简单的歌", "周某"), // 檔名會拼進網址，不能有路徑
    ]
    .join("\n")
}

#[test]
fn the_index_keeps_live_versions_apart() {
    let entries = parse_index(&index());
    let find = |title, artist| -> Vec<(String, bool)> {
        let found = find_entries(&entries, &track(title, artist));
        found.into_iter().map(|f| (f.file, f.sure)).collect()
    };
    assert_eq!(find("簡單的歌", "周某"), [("a.ttml".into(), true)]);
    assert_eq!(find("簡單的歌 - Live", "周某"), [("b.ttml".into(), true)]);
    assert_eq!(find("夜の歌", "Utaite"), [("c.ttml".into(), false)]); // 要另外核對時間
    assert_eq!(find("別的歌", "周某"), []);
}

#[test]
fn the_index_is_downloaded_once_and_survives_being_offline() {
    let dir = std::env::temp_dir().join(format!("lyrics-index-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("amll-index.jsonl");
    let asked = RefCell::new(Vec::new());
    let online = |url: String| {
        let text = if url.ends_with(".jsonl") {
            index()
        } else {
            r#"<body><p><span begin="1" end="2">字</span></p></body>"#.into()
        };
        asked.borrow_mut().push(url);
        async move { Ok(Reply { status: 200, text }) }
    };
    let offline = |_: String| async { Err::<Reply, _>("斷線".to_string()) };
    let song = track("簡單的歌", "周某");

    // 沒有快取又斷線時要說明原因，不能當作找不到
    assert!(run(WordLyrics::new(cache.clone()).candidates(&song, offline)).is_err());

    let mut words = WordLyrics::new(cache.clone());
    let found = run(words.candidates(&song, online)).unwrap();
    assert_eq!(found[0].id, "amll:a.ttml"); // 「換歌詞」的紀錄靠這個名稱
    run(words.candidates(&song, online)).unwrap();
    run(WordLyrics::new(cache.clone()).candidates(&song, online)).unwrap(); // 重新開啟
    let downloads = asked
        .borrow()
        .iter()
        .filter(|u| u.ends_with(".jsonl"))
        .count();
    assert_eq!(downloads, 1);

    // 過期又斷線時先用舊的
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 24 * 60 * 60);
    std::fs::File::options()
        .write(true)
        .open(&cache)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let other = track("別的歌", "周某");
    assert_eq!(
        run(WordLyrics::new(cache).candidates(&other, offline)),
        Ok(vec![])
    );
    std::fs::remove_dir_all(dir).unwrap();
}

// ---------- 解析 ----------
#[test]
fn lyricsfile_ignores_ends_filled_in_by_the_site() {
    // 舊歌詞的結尾是自動填的，照用的話間奏就判斷不出來
    let lines = lyricsfile::parse(
        "version: '1.0'\nlines:\n- {text: 一, start_ms: 1000, end_ms: 3000}\n- {text: '', start_ms: 3000, end_ms: 12000}\n- {text: 二, start_ms: 12000}",
    );
    assert!(lines.len() == 3 && lines.iter().all(|l| l.end.is_none()));
    let shown = finish(&lines, 20.0).0;
    let shown: Vec<_> = shown
        .iter()
        .map(|l| if l.rest { "…" } else { &l.text })
        .collect();
    assert_eq!(shown, ["一", "…", "二"]);
}

#[test]
fn lyricsfile_repairs_spaces_and_rejects_foreign_words() {
    let lines = lyricsfile::parse(
        "version: '1.0'\nlines:\n- {text: Hello big world, start_ms: 0, words: [{text: Hello, start_ms: 0}, {text: big, start_ms: 500}, {text: world, start_ms: 900}]}\n- {text: 完全不同, start_ms: 2000, words: [{text: 別的, start_ms: 2000}]}",
    );
    let words: Vec<_> = lines[0]
        .words
        .iter()
        .flatten()
        .map(|w| w.text.as_str())
        .collect();
    assert_eq!(words, ["Hello ", "big ", "world"]);
    assert_eq!(lines[1].words, None);
}

#[test]
fn unsafe_or_unknown_lyricsfiles_are_skipped() {
    for bad in [
        "",
        ": [",
        "version: '1.0'",
        "version: '2.0'\nlines: [{text: a, start_ms: 0}]",
        "version: '1.0'\nlines: [{text: a, start_ms: 0}]\nlines: [{text: b, start_ms: 0}]",
        "version: '1.0'\nx: &a [{text: a, start_ms: 0}]\nlines: *a", // 別名可以用來撐爆記憶體
    ] {
        assert_eq!(lyricsfile::parse(bad), [], "{bad}");
    }
}

#[test]
fn ttml_keeps_only_the_lead_vocal() {
    let lines = ttml::parse(
        r#"<body><p begin="1:01.5"><span begin="1:01.500" end="1:02.000">Rock</span> <span begin="1:02.000" end="1:03.000">&amp; roll</span><span ttm:role="x-bg"><span begin="1:03.0" end="1:03.5">(oh)</span></span><span ttm:role="x-translation">搖滾</span></p></body>"#,
    );
    assert_eq!(lines[0].text, "Rock & roll");
    let words = vec![word(61.5, 62.0, "Rock "), word(62.0, 63.0, "& roll")];
    assert_eq!(lines[0].words, Some(words));
}

#[test]
fn estimated_words_cover_the_line_and_stay_inside_it() {
    let lrc = parse_lrc("[00:01.00]きょうは、good morning！\n[00:05.00]次");
    let (lines, timing) = finish(&lrc, 60.0);
    assert_eq!(timing, Timing::Estimated);
    let words = lines[0].words.as_ref().unwrap();
    assert_eq!(
        words.iter().map(|w| w.text.as_str()).collect::<String>(),
        lines[0].text
    );
    assert!(words.iter().all(|w| w.end > w.time));
    assert!(words.is_sorted_by(|a, b| a.end <= b.time));
    assert!(words[0].time == 1.0 && words.last().unwrap().end <= 5.0);
}

#[test]
fn simplified_lyrics_become_traditional_and_others_stay() {
    let lines = |text: &str| texts(&[text]);
    let mut song = lines("头发乱了");
    song[0].words = Some(vec![
        word(0.0, 1.0, "头"),
        word(1.0, 2.0, "发"),
        word(2.0, 3.0, "乱了"),
    ]);
    let out = &localize(song)[0];
    let words: Vec<_> = out
        .words
        .iter()
        .flatten()
        .map(|w| w.text.as_str())
        .collect();
    assert_eq!(
        (out.text.as_str(), words),
        ("頭髮亂了", vec!["頭", "髮", "亂了"])
    ); // 單看「发」會變成「發」
    for text in ["国の会話", "後面的房間裡有一隻貓"] {
        assert_eq!(localize(lines(text)), lines(text));
    }
    assert!(has_words(&parse_lrc(
        "[00:01.00]<00:01.00>逐<00:01.50>字<00:02.20>"
    )));
}

// ---------- 播放進度 ----------
const T0: f64 = 1_000_000.0;

fn snap(change: impl FnOnce(&mut Snapshot)) -> Snapshot {
    let mut snap = Snapshot {
        title: "A".into(),
        artist: "x".into(),
        album: String::new(),
        position: 10.0,
        duration: 200.0,
        updated_at: T0,
        playing: true,
    };
    change(&mut snap);
    snap
}

fn near(tracker: &Tracker, ms: f64, seconds: f64) {
    let p = tracker.position_at(T0 + ms);
    assert!((p - seconds).abs() < 0.01, "{p} 應接近 {seconds}");
}

#[test]
fn repeated_snapshots_do_not_jump_back() {
    let mut t = Tracker::default();
    for i in 0..=32 {
        t.update(Some(&snap(|_| ())), T0 + i as f64 * 250.0);
    }
    near(&t, 8000.0, 18.0);
}

#[test]
fn resuming_works_even_without_a_new_position() {
    let mut t = Tracker::default();
    t.update(Some(&snap(|_| ())), T0);
    t.update(Some(&snap(|s| s.playing = false)), T0 + 3000.0);
    near(&t, 9000.0, 13.0);
    t.update(Some(&snap(|_| ())), T0 + 9000.0);
    near(&t, 10000.0, 14.0);
}

#[test]
fn a_new_song_does_not_inherit_the_old_position() {
    let mut t = Tracker::default();
    let new = |s: &mut Snapshot| {
        s.title = "B".into();
        s.position = 190.0;
    };
    t.update(Some(&snap(|s| s.position = 190.0)), T0);
    t.update(Some(&snap(new)), T0 + 5000.0); // 歌名先到，進度還是上一首的
    near(&t, 5000.0, 0.0);
    assert_eq!(t.duration(), 0.0);
    let fresh = snap(|s| {
        s.title = "B".into();
        (s.position, s.duration, s.updated_at) = (0.1, 240.0, T0 + 5300.0);
    });
    t.update(Some(&fresh), T0 + 5500.0);
    near(&t, 5500.0, 0.3);
    assert_eq!(t.duration(), 240.0);
    t.update(None, T0 + 6000.0);
    assert_eq!(t.key(), "");
}

// ---------- 瀏覽器給的歌名 ----------
#[test]
fn web_titles_lose_promotion_but_keep_the_version() {
    for (title, artist, name, singer) in [
        ("夜空", "示範樂團", "夜空", "示範樂團"),
        ("Alpha (Official Music Video)", "Demo", "Alpha", "Demo"),
        ("Demo - Alpha [Official Video]", "Demo", "Alpha", "Demo"),
        ("Alpha – Demo", "Demo", "Alpha", "Demo"),
        (
            "示範樂團 - 夜空【官方 MV】",
            "示範樂團 Demo Band",
            "夜空",
            "示範樂團 Demo Band",
        ),
        (
            "示範樂團「夜空」Official Music Video",
            "示範樂團",
            "夜空",
            "示範樂團",
        ),
        ("示範樂團『夜空』MV", "示範樂團", "夜空", "示範樂團"),
        ("Alpha", "Demo - Topic", "Alpha", "Demo"),
        // 版本不同，時間軸也不同
        (
            "Alpha (Official Live Video)",
            "Demo",
            "Alpha (Official Live Video)",
            "Demo",
        ),
        ("Alpha (Remix)", "Demo", "Alpha (Remix)", "Demo"),
        // 看起來像附註，其實是歌名
        ("Alpha - Beta", "Demo", "Alpha - Beta", "Demo"),
        ("MV", "Demo", "MV", "Demo"),
        ("(Official)", "Demo", "(Official)", "Demo"),
        ("Audio", "Demo", "Audio", "Demo"),
    ] {
        assert_eq!(tidy(title, artist), (name.into(), singer.into()), "{title}");
    }
}
