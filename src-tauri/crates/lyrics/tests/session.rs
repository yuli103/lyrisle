//! 查詢的時機、過期的結果、換歌詞的選擇。

use lyrics::{
    session::{Lookup, Session, Status},
    Line, Track, Version,
};
use std::{collections::HashMap, time::Duration};

fn track(title: &str, duration: f64) -> Track {
    Track {
        title: title.into(),
        artist: "人".into(),
        album: "輯".into(),
        duration,
    }
}

/// prefix 不同，內容就不同，不會被當成重複的合併
fn version(id: &str, prefix: &str, artist: bool) -> Version {
    let line = |i: usize| Line {
        time: i as f64,
        text: format!("{prefix}第{i}句歌詞"),
        ..Default::default()
    };
    Version {
        id: id.into(),
        source: "LRCLIB",
        lines: (1..7).map(line).collect(),
        instrumental: false,
        diff: 0.0,
        exact: false,
        artist,
        alias: false,
        same_name: true,
        sure: false,
    }
}

fn sure(id: &str) -> Version {
    Version {
        source: "AMLL",
        sure: true,
        ..version(id, "丙", false)
    }
}

/// 查完一首有兩份歌詞的歌
fn ready(session: &mut Session, song: &Track) -> Option<Lookup> {
    let lookup = session.follow(Some(song)).unwrap();
    assert!(session.begin(&lookup));
    session.finish(
        &lookup,
        Ok(vec![version("甲", "甲", true), version("乙", "乙", false)]),
        vec![],
    )
}

#[test]
fn a_song_is_looked_up_once_and_waits_for_its_length() {
    let mut s = Session::default();
    let early = s.follow(Some(&track("歌", 0.0))).unwrap();
    let full = s.follow(Some(&track("歌", 200.0))).unwrap();
    assert!(early.after > full.after); // 長度還沒到，多等一下就不用查兩次
    assert!(s.follow(Some(&track("歌", 200.0))).is_none()); // 狀態每次更新都會呼叫
    assert!(!s.begin(&early));
    assert!(s.begin(&full));
}

#[test]
fn late_results_never_replace_the_next_song() {
    let mut s = Session::default();
    let old = s.follow(Some(&track("舊", 200.0))).unwrap();
    s.begin(&old);
    s.follow(Some(&track("新", 200.0)));
    s.preview(&old, &version("甲", "甲", true));
    s.finish(&old, Ok(vec![version("甲", "甲", true)]), vec![]);
    assert_eq!(s.lyrics.status, Status::Loading);
    s.follow(None);
    assert_eq!(s.lyrics.status, Status::Idle);
}

#[test]
fn next_version_cycles_through_hidden_and_back_to_default() {
    let song = track("歌", 200.0);
    let key = "歌\n人\n輯"; // choices.json 的格式，改了以前的選擇會失效
    let mut s = Session::default();
    assert!(!s.next_version()); // 還沒查到之前按了沒有作用
    ready(&mut s, &song);
    assert_eq!((s.lyrics.index, s.lyrics.count), (Some(0), 2));
    assert!(s.next_version());
    assert_eq!((s.lyrics.index, s.choices[key].as_str()), (Some(1), "乙"));
    s.next_version();
    assert_eq!(
        (s.lyrics.status, s.choices[key].as_str()),
        (Status::Hidden, "hidden")
    );
    s.next_version();
    assert_eq!(s.lyrics.index, Some(0));
    assert!(s.choices.is_empty());
}

#[test]
fn a_remembered_choice_is_used_and_not_flashed_over() {
    let song = track("歌", 200.0);
    let mut s = Session::new(HashMap::from([("歌\n人\n輯".into(), "乙".into())]));
    let lookup = s.follow(Some(&song)).unwrap();
    s.begin(&lookup);
    s.preview(&lookup, &version("甲", "甲", true)); // 先閃過別份會讓人以為選擇沒記住
    assert_eq!(s.lyrics.status, Status::Loading);
    ready_again(&mut s, &lookup);
    assert_eq!(
        s.lyrics.lines.iter().find(|l| !l.rest).unwrap().text,
        "乙第1句歌詞"
    );

    // 重新查詢會忘記選擇，而且不用快取
    let again = s.reload().unwrap();
    assert!(s.choices.is_empty());
    assert_eq!(again.after, Duration::ZERO);
    assert!(s.begin(&again));
}

fn ready_again(s: &mut Session, lookup: &Lookup) {
    let found = vec![version("甲", "甲", true), version("乙", "乙", false)];
    assert_eq!(s.finish(lookup, Ok(found), vec![]), None);
}

#[test]
fn coming_back_to_a_song_uses_the_cache() {
    let mut s = Session::default();
    ready(&mut s, &track("歌", 200.0));
    ready(&mut s, &track("別的", 200.0));
    let back = s.follow(Some(&track("歌", 200.0))).unwrap();
    assert!(!s.begin(&back)); // false：不用連網
    assert_eq!(s.lyrics.status, Status::Ok);
}

#[test]
fn an_outage_retries_and_is_not_reported_as_missing() {
    let mut s = Session::default();
    let lookup = s.follow(Some(&track("歌", 200.0))).unwrap();
    s.begin(&lookup);
    let retry = s.finish(&lookup, Err("斷線".into()), vec![]).unwrap();
    assert_eq!(s.lyrics.status, Status::Error);
    assert!(retry.after >= Duration::from_secs(10));

    // LRCLIB 斷線時先用 AMLL 的，但仍要重試
    assert!(s.begin(&retry));
    let retry = s
        .finish(&retry, Err("斷線".into()), vec![sure("丙")])
        .unwrap();
    assert_eq!(
        (s.lyrics.status, s.lyrics.source),
        (Status::Ok, Some("AMLL"))
    );
    assert!(s.begin(&retry)); // 沒有存進快取
}

#[test]
fn doubtful_lyrics_wait_for_the_user() {
    let mut s = Session::default();
    let lookup = s.follow(Some(&track("歌", 200.0))).unwrap();
    s.begin(&lookup);
    s.finish(&lookup, Ok(vec![version("乙", "乙", false)]), vec![]);
    assert_eq!((s.lyrics.status, s.lyrics.index), (Status::Unsure, None));
    assert!(s.next_version());
    assert_eq!(s.lyrics.status, Status::Ok);
}
