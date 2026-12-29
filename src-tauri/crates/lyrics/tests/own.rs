//! 手動搜尋和匯入的歌詞。

use lyrics::{
    lrclib::find,
    own::{import, Own},
    run,
    session::{Session, Status},
    tracker::key,
    Line, Reply, Track, Version,
};
use std::cell::RefCell;

const LRC: &str = "[ti:測試]\r\n[00:01.00]第一句\r\n[00:03.50]第二句\r\n[00:05.00]\r\n";

fn track(title: &str) -> Track {
    Track {
        title: title.into(),
        artist: "人".into(),
        duration: 200.0,
        ..Default::default()
    }
}

fn found() -> Version {
    let line = |i: usize| Line {
        time: i as f64,
        text: format!("查到的第{i}句"),
        ..Default::default()
    };
    Own {
        id: "lrclib:1".into(),
        imported: false,
        lines: (1..7).map(line).collect(),
    }
    .version()
}

fn texts(own: &Own) -> Vec<&str> {
    own.lines.iter().map(|l| l.text.as_str()).collect()
}

#[test]
fn files_in_common_encodings_are_readable() {
    let expected = ["第一句", "第二句", ""];
    assert_eq!(texts(&import(LRC.as_bytes()).unwrap()), expected);
    let utf16: Vec<u8> = std::iter::once(0xfeff)
        .chain(LRC.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(texts(&import(&utf16).unwrap()), expected);

    let song = |lines: [&str; 4]| -> String {
        let row = |(i, l): (usize, &&str)| format!("[00:{:02}.00]{l}\n", i + 1);
        lines.iter().enumerate().map(row).collect()
    };
    for (encoding, lines) in [
        (
            encoding_rs::GBK,
            [
                "今天的天气非常好",
                "我们一起去海边散步",
                "风轻轻吹过树叶",
                "时间慢慢地走",
            ],
        ),
        (
            encoding_rs::BIG5,
            [
                "今天的天氣非常好",
                "我們一起去海邊散步",
                "風輕輕吹過樹葉",
                "時間慢慢地走",
            ],
        ),
        (
            encoding_rs::SHIFT_JIS,
            [
                "今日はとても天気がいい",
                "いっしょに海まで歩こう",
                "風が葉っぱをゆらす",
                "時間はゆっくり進む",
            ],
        ),
    ] {
        let text = song(lines);
        let (bytes, _, lost) = encoding.encode(&text);
        assert!(!lost);
        assert_eq!(
            texts(&import(&bytes).unwrap()),
            lines,
            "{}",
            encoding.name()
        );
    }
}

#[test]
fn a_second_line_at_the_same_time_is_the_translation() {
    let own = import("[00:01.00]Hello there\n[00:01.00]你好\n[00:04.00]Bye\n".as_bytes()).unwrap();
    assert_eq!(texts(&own), ["Hello there", "Bye"]);
    assert_eq!(own.lines[0].translation.as_deref(), Some("你好"));
    // 沒有時間的不能用
    assert_eq!(import("只有文字\n沒有時間".as_bytes()), None);
    assert_eq!(import(b"[00:01.00]\n"), None);
    assert_eq!(import(&[0, 159, 146, 150]), None);
}

#[test]
fn own_lyrics_come_first_and_survive_being_offline() {
    let song = track("歌");
    let mut s = Session::default();
    let lookup = s.follow(Some(&song)).unwrap();
    assert!(s.begin(&lookup));
    s.finish(&lookup, Ok(vec![]), vec![]);
    assert_eq!(s.lyrics.status, Status::Missing);

    let own = import(LRC.as_bytes()).unwrap();
    assert_eq!(s.set_own(&key(&song), Some(own.clone())), None);
    assert_eq!(
        (s.lyrics.status, s.lyrics.source),
        (Status::Ok, Some("LRC"))
    );
    assert_eq!((s.lyrics.index, s.lyrics.count), (Some(0), 1));

    // 重開程式：不用等查詢，連不上也照樣顯示
    let mut again = Session::default();
    again.own.insert(key(&song), own.clone());
    let lookup = again.follow(Some(&song)).unwrap();
    assert_eq!(again.lyrics.id, own.id);
    assert!(again.begin(&lookup));
    again.preview(&lookup, &found());
    assert_eq!(again.lyrics.id, own.id);
    let retry = again.finish(&lookup, Err("斷線".into()), vec![]).unwrap();
    assert_eq!(again.lyrics.id, own.id);

    // 查到別的也不會蓋掉，但可以輪著換
    assert!(again.begin(&retry));
    again.finish(&retry, Ok(vec![found()]), vec![]);
    assert_eq!(
        (again.lyrics.id.as_str(), again.lyrics.count),
        (own.id.as_str(), 2)
    );
    assert!(again.next_version());
    assert_eq!(again.lyrics.id, "lrclib:1");
    again.next_version();
    assert_eq!(again.lyrics.status, Status::Hidden);
    again.next_version();
    assert_eq!(again.lyrics.id, own.id);

    // 改回自動
    assert_eq!(again.set_own(&key(&song), None), None);
    assert_eq!(
        (again.lyrics.id.as_str(), again.lyrics.count),
        ("lrclib:1", 1)
    );
}

#[test]
fn own_lyrics_only_apply_to_their_song() {
    let (old, new) = (track("舊"), track("新"));
    let mut s = Session::default();
    s.follow(Some(&old));
    s.follow(Some(&new));
    // 選檔案的時候換歌了：記在原本那首，不影響正在播的
    let own = import(LRC.as_bytes()).unwrap();
    assert_eq!(s.set_own(&key(&old), Some(own.clone())), None);
    assert_eq!(s.lyrics.status, Status::Loading);
    s.follow(Some(&old));
    assert_eq!(s.lyrics.id, own.id);
    // 還沒查過就改回自動，要去查
    assert!(s.set_own(&key(&old), None).is_some());
}

#[test]
fn a_manual_search_shows_what_the_automatic_one_rejects() {
    let item = |id: i64, name: &str, duration: f64, lyrics: &str| serde_json::json!({ "id": id, "trackName": name, "artistName": "別人", "duration": duration, "syncedLyrics": lyrics });
    let reply = serde_json::json!([
        item(1, "完全不同的歌名", 300.0, "[00:01.00]一"),
        item(2, "沒有同步歌詞", 200.0, ""),
        item(3, "長度接近", 201.0, "[00:01.00]三"),
        { "id": "格式不對" },
    ])
    .to_string();
    let asked = RefCell::new(Vec::new());
    let get = |url: String| {
        asked.borrow_mut().push(url);
        std::future::ready(Ok(Reply {
            status: 200,
            text: reply.clone(),
        }))
    };
    let list = run(find(" a b ", "c&d", 200.0, get)).unwrap();
    let ids: Vec<&str> = list.iter().map(|f| f.own.id.as_str()).collect();
    assert_eq!(ids, ["lrclib:3", "lrclib:1"]);
    assert_eq!(
        *asked.borrow(),
        [
            "https://lrclib.net/api/search?track_name=a+b&artist_name=c%26d",
            "https://lrclib.net/api/search?q=a+b+c%26d"
        ]
    );
    let never = |_: String| -> std::future::Ready<Result<Reply, String>> { unreachable!() };
    assert_eq!(run(find("  ", "", 0.0, never)), Ok(vec![]));
    let down = |_: String| std::future::ready(Err::<Reply, _>("斷線".to_string()));
    assert!(run(find("a", "", 0.0, down)).is_err());
}
