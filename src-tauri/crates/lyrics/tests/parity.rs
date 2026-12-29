//! 和以前的 JavaScript 版逐題對照。題目與答案是移除 JavaScript 版之前產生的。
//! 環境變數 PARITY_FILE 可以換成另一份題目，例如用真實歌名產生的大量題目。

use lyrics::{
    chinese::{localize, to_simplified},
    lrclib::{collect, inspect, parse_lrc, rank, Item},
    lyricsfile,
    matching::*,
    run,
    search::arrange,
    timing::*,
    tracker::{Snapshot, Tracker},
    ttml,
    wordlyrics::*,
    Line, Reply, Track, Version,
};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::BTreeMap};

fn de<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap()
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}

/// 數字容許極小的誤差；沒有的欄位和 null 視為相同
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => a.keys().chain(b.keys()).all(|k| {
            same(
                a.get(k).unwrap_or(&Value::Null),
                b.get(k).unwrap_or(&Value::Null),
            )
        }),
        _ => a == b,
    }
}

fn lines(v: Vec<Line>) -> Value {
    let mut out = json!(v);
    for l in out.as_array_mut().unwrap() {
        let l = l.as_object_mut().unwrap();
        if l["rest"] == json!(false) {
            l.remove("rest");
        }
        // JavaScript 版沒有翻譯和讀音，由 rules.rs 檢查
        l.remove("translation");
        l.remove("roman");
    }
    out
}

fn answer(name: &str, input: &Value, index: &RefCell<Vec<Entry>>) -> Value {
    match name {
        "title" => {
            let t = text(input);
            let f = title_forms(t);
            json!([
                norm(t),
                clean(t),
                variant(t),
                language(t),
                clean_title(t),
                f.main,
                f.whole,
                f.alt
            ])
        }
        "firstArtist" => json!(first_artist(text(input))),
        "sameTitle" => json!(same_title(text(&input[0]), text(&input[1]))),
        "artist" => {
            let (a, b) = (text(&input[0]), text(&input[1]));
            json!([same_artist(a, b), maybe_alias(a, b)])
        }
        "index" => {
            let rows: Vec<String> = de(input);
            *index.borrow_mut() = parse_index(&rows.join("\n"));
            json!(index.borrow().len())
        }
        "find" => {
            let found = find_entries(&index.borrow(), &de(input));
            found
                .iter()
                .map(|f| json!({"file": f.file, "sure": f.sure, "album": f.album}))
                .collect()
        }
        "lrc" => lines(parse_lrc(text(input))),
        "lyricsfile" => lines(lyricsfile::parse(text(input))),
        "ttml" => lines(ttml::parse(text(input))),
        "units" => {
            let t = text(input);
            json!([split_units(t), weigh(t, false), weigh(t, true)])
        }
        "layout" => {
            let texts: Vec<String> = de(input);
            let song: Vec<Line> = texts
                .into_iter()
                .map(|text| Line {
                    text,
                    ..Default::default()
                })
                .collect();
            json!([is_japanese(&song), is_vertical(&song)])
        }
        "finish" => {
            let (out, timing) = finish(&de::<Vec<Line>>(&input[0]), input[1].as_f64().unwrap());
            let timing = if timing == Timing::Exact {
                "exact"
            } else {
                "estimated"
            };
            json!({"lines": lines(out), "timing": timing})
        }
        "localize" => lines(localize(de(input))),
        "simplified" => json!(to_simplified(text(input))),
        "compare" => {
            let (a, b): (Vec<Line>, Vec<Line>) = (de(&input[0]), de(&input[1]));
            let fit = match compare(&a, &b) {
                Fit::Shift(s) => json!(s),
                Fit::No => Value::Null,
                Fit::Unknown => json!("undefined"),
            };
            json!([fit, overlap(&a, &b)])
        }
        "arrange" => {
            let track: Track = de(&input["track"]);
            let items: Vec<Item> = de(&input["items"]);
            let first_exact = input["exact"] == json!(true);
            let entries: Vec<Version> = items
                .iter()
                .enumerate()
                .filter_map(|(i, item)| inspect(item, &track, i == 0 && first_exact))
                .collect();
            let others: Vec<Version> = input["amll"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    let file = text(&v["id"]).strip_prefix("amll:").unwrap();
                    amll(file, v["sure"] == json!(true), de(&v["lines"]))
                })
                .collect();
            let ranked = rank(&entries);
            let ids: Vec<&str> = ranked.versions.iter().map(|v| v.id.as_str()).collect();
            let choices = arrange(&entries, &others);
            let versions: Vec<Value> = choices
                .versions
                .into_iter()
                .map(|v| json!({"id": v.id, "source": v.source, "instrumental": v.instrumental, "lines": lines(v.lines)}))
                .collect();
            json!({
                "best": ranked.best.then(|| ids[0]), "support": ranked.support, "ranked": ids,
                "found": choices.found, "versions": versions,
            })
        }
        "urls" => {
            let urls = RefCell::new(Vec::new());
            let get = |url: String| {
                let status = if url.contains("/get") { 404 } else { 200 };
                urls.borrow_mut().push(url);
                async move {
                    Ok(Reply {
                        status,
                        text: "[]".into(),
                    })
                }
            };
            run(collect(&de(input), get, |_| {})).unwrap();
            json!(urls.into_inner())
        }
        "tracker" => {
            let mut tracker = Tracker::default();
            let steps = input.as_array().unwrap().iter().map(|step| {
                let now = step["now"].as_f64().unwrap();
                let s = &step["snap"];
                let number = |key: &str| s[key].as_f64().unwrap();
                let snap = s.is_object().then(|| Snapshot {
                    title: text(&s["title"]).into(),
                    artist: text(&s["artist"]).into(),
                    album: text(&s["album"]).into(),
                    position: number("position"),
                    duration: number("duration"),
                    updated_at: number("updatedAt"),
                    playing: s["playing"] == json!(true),
                });
                tracker.update(snap.as_ref(), now);
                let (position, at) = tracker.raw();
                let out = json!([
                    tracker.key(),
                    tracker.duration(),
                    tracker.playing,
                    position,
                    at,
                    tracker.position_at(now + 700.0)
                ]);
                if same(&out, &step["out"]) {
                    Value::Null
                } else {
                    out
                }
            });
            steps
                .filter(|s| !s.is_null())
                .collect::<Vec<_>>()
                .first()
                .cloned()
                .unwrap_or_default()
        }
        "han" => json!(han()
            .map(|c| to_simplified(&c.to_string()))
            .collect::<String>()),
        "hanTw" => json!(han()
            .map(|c| {
                let line = Line {
                    text: format!("头发乱了{c}"),
                    ..Default::default()
                };
                localize(vec![line])[0]
                    .text
                    .chars()
                    .skip(4)
                    .collect::<String>()
            })
            .collect::<String>()),
        other => panic!("沒有對應的題型：{other}"),
    }
}

fn han() -> impl Iterator<Item = char> {
    '\u{4e00}'..'\u{9fa6}'
}

#[test]
fn matches_the_javascript_version() {
    let path = std::env::var("PARITY_FILE")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parity.json").into());
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let index = RefCell::new(Vec::new());
    let mut wrong: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for case in &cases {
        let name = text(&case["fn"]);
        let got = answer(name, &case["in"], &index);
        let count = wrong.entry(name).or_default();
        count.1 += 1;
        if same(&got, &case["out"]) {
            continue;
        }
        count.0 += 1;
        if name.starts_with("han") {
            let pairs = text(&got).chars().zip(text(&case["out"]).chars());
            let list: Vec<String> = han()
                .zip(pairs)
                .filter(|(_, (a, b))| a != b)
                .map(|(c, (a, b))| format!("{c}→{a}（JS {b}）"))
                .collect();
            println!("{name} 差 {} 字：{}", list.len(), list.join(" "));
        } else if count.0 <= 6 {
            let cut = |v: &Value| v.to_string().chars().take(700).collect::<String>();
            println!(
                "{name}\n  題 {}\n  得 {}\n  應 {}",
                cut(&case["in"]),
                cut(&got),
                cut(&case["out"])
            );
        }
    }
    println!("（錯, 總數）{wrong:?}");
    assert!(wrong.values().all(|w| w.0 == 0));
}
