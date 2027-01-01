//! 整個畫面的離屏繪製。圖存在 target/preview，排版改過之後可以看一遍。

use super::{adjust_lead, geometry::Tool, morph, scene::Scene, wanted_layout, Others, Step};
use crate::{
    render::{
        lang,
        painter::{Anchor, Bar, Mark, Picture, Rect, Text},
        testing::{back, save, Bench},
        tween::Tween,
    },
    settings::{Layout, Settings},
};
use lyrics::{
    demo,
    session::{Lyrics, Status},
    timing::finish,
    tracker::Snapshot,
    Line, Word,
};

const START: f64 = 1000.0;

fn settings(layout: Layout, locked: bool) -> Settings {
    Settings {
        layout,
        locked,
        font: "auto".into(),
        ..Default::default()
    }
}

/// 一首正在播的歌
fn scene(settings: Settings, status: Status, lines: Vec<Line>) -> Scene {
    let mut scene = Scene::new(settings);
    let snapshot = Snapshot {
        title: "示範曲".into(),
        artist: "Demo".into(),
        duration: demo::DURATION,
        updated_at: START * 1000.0,
        playing: true,
        ..Default::default()
    };
    scene.tracker.update(Some(&snapshot), START * 1000.0);
    let (lines, timing) = finish(&lines, demo::DURATION);
    scene.set_lyrics(Lyrics {
        status,
        lines,
        timing,
        index: Some(0),
        count: 3,
        ..Default::default()
    });
    scene
}

fn japanese() -> Vec<Line> {
    let line = |time: f64, text: &str| Line {
        time,
        text: text.into(),
        words: Some(vec![Word {
            time,
            end: time + 3.0,
            text: text.into(),
        }]),
        ..Default::default()
    };
    vec![
        line(1.0, "窓の外に小さな風が吹く"),
        line(5.0, "午後3時15分、駅前で「またね」と手を振った"),
        line(9.0, "静かな夜だ!(もう少し)"),
        line(13.0, "明日の朝まで歩いていこう"),
    ]
}

/// 畫 t 秒時的樣子；先走過前面的時間，動畫才會到位
fn shot(bench: &mut Bench, scene: &mut Scene, name: &str, css: (u32, u32), scale: f32, t: f64) {
    let size = ((css.0 as f32 * scale) as u32, (css.1 as f32 * scale) as u32);
    let photo = match scene.settings.soft {
        true => dusk(size),
        false => back(size, |x, y| {
            let v =
                |f: f32, p: f32| (((x * f + y * 0.011 + p).sin() * 0.5 + 0.5) * 110.0 + 70.0) as u8;
            [v(0.006, 0.0), v(0.009, 2.0), v(0.004, 4.0)]
        }),
    };
    let glass = scene.settings.material == "glass" || scene.behind_glass();
    if glass {
        bench.look(&photo, size);
    }
    let text = &bench.painter.text;
    scene.picture(text, size, scale, glass, START + t - 2.0);
    scene.picture(text, size, scale, glass, START + t - 1.5);
    let picture = scene.picture(text, size, scale, glass, START + t);
    save(name, size, &bench.render(&photo, &picture));
}

/// 歌詞很長、視窗很窄時，標籤和收放封面的按鈕不能疊在歌詞上
#[test]
fn previews_of_the_labels_around_long_lyrics() {
    let bench = &mut Bench::new();
    for (look, soft) in [("tactical", false), ("soft", true)] {
        for (name, layout, size) in [
            ("wide", Layout::Classic, (700, 300)),
            ("tall-330", Layout::Mincho, (330, 760)),
            ("tall-640", Layout::Mincho, (640, 900)),
        ] {
            let set = Settings {
                soft,
                ..settings(layout, false)
            };
            let mut s = scene(set, Status::Ok, demo::lines());
            shot(
                bench,
                &mut s,
                &format!("labels-{look}-{name}"),
                size,
                1.25,
                17.0,
            );
        }
    }
}

#[test]
fn previews() {
    let bench = &mut Bench::new();
    let classic = |locked| settings(Layout::Classic, locked);
    let mincho = |locked| settings(Layout::Mincho, locked);
    let demo = |s: Settings| scene(s, Status::Ok, demo::lines());

    shot(
        bench,
        &mut demo(classic(false)),
        "classic-unlocked",
        (900, 300),
        1.25,
        11.5,
    );
    shot(
        bench,
        &mut demo(classic(true)),
        "classic-locked",
        (900, 300),
        1.25,
        19.5,
    );
    shot(
        bench,
        &mut demo(classic(true)),
        "classic-rest",
        (600, 200),
        1.25,
        24.5,
    );
    let glass = Settings {
        material: "glass".into(),
        font: "kai".into(),
        font_size: 40,
        ..classic(false)
    };
    shot(
        bench,
        &mut demo(glass),
        "classic-glass",
        (900, 300),
        1.25,
        4.2,
    );
    let small = Settings {
        font_size: 18,
        ..classic(false)
    };
    shot(
        bench,
        &mut demo(small.clone()),
        "classic-small",
        (420, 140),
        1.25,
        11.5,
    );
    let mut tiny = demo(small);
    tiny.pointer = Some((20.0, 20.0));
    shot(
        bench,
        &mut tiny,
        "classic-tiny-hover",
        (300, 60),
        1.25,
        11.5,
    );

    let tate = |s: Settings| scene(s, Status::Ok, japanese());
    shot(
        bench,
        &mut tate(mincho(false)),
        "mincho-unlocked",
        (340, 700),
        1.25,
        7.0,
    );
    shot(
        bench,
        &mut tate(mincho(true)),
        "mincho-locked",
        (340, 500),
        1.25,
        10.5,
    );
    let glass = Settings {
        material: "glass".into(),
        font_size: 44,
        ..mincho(true)
    };
    shot(
        bench,
        &mut tate(glass),
        "mincho-glass",
        (340, 500),
        1.25,
        10.5,
    );

    let mut waiting = scene(classic(false), Status::Loading, Vec::new());
    shot(bench, &mut waiting, "status", (900, 300), 1.25, 1.0);
    let mut waiting = scene(mincho(false), Status::Missing, Vec::new());
    shot(bench, &mut waiting, "status-mincho", (340, 700), 1.25, 1.0);

    // 提前和字體的名稱會讓工具列變長，用最擠的情況看
    for code in ["en", "ja"] {
        lang::set(code);
        let small = Settings {
            font: "hand".into(),
            font_size: 18,
            ..classic(false)
        };
        let mut s = demo(small);
        s.song_lead = -0.3;
        shot(
            bench,
            &mut s,
            &format!("{code}-small"),
            (420, 140),
            1.25,
            11.5,
        );
        let mut idle = scene(classic(false), Status::Idle, Vec::new());
        shot(
            bench,
            &mut idle,
            &format!("{code}-idle"),
            (900, 300),
            1.25,
            1.0,
        );
        let mut idle = scene(mincho(false), Status::Idle, Vec::new());
        shot(
            bench,
            &mut idle,
            &format!("{code}-idle-mincho"),
            (340, 700),
            1.25,
            1.0,
        );
    }
    lang::set("zh");

    let cover = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png")).unwrap();
    bench.painter.set_art(&cover);
    for (name, css, layout) in [
        ("cover-wide", (900, 300), Layout::Classic),
        ("cover-square", (360, 340), Layout::Classic),
        ("cover-mincho", (340, 700), Layout::Mincho),
    ] {
        let mut s = scene(settings(layout, false), Status::Loading, Vec::new());
        s.cover = Some(("示範曲".into(), "Demo".into()));
        shot(bench, &mut s, name, css, 1.25, 3.0);
    }
    for (font, _) in [
        ("tactical", 0),
        ("gothic", 0),
        ("mincho", 0),
        ("round", 0),
        ("kai", 0),
        ("hand", 0),
    ] {
        let s = Settings {
            font: font.into(),
            ..classic(true)
        };
        shot(
            bench,
            &mut demo(s.clone()),
            &format!("font-{font}"),
            (520, 220),
            1.25,
            11.5,
        );
        let line = |time: f64, text: &str| Line {
            time,
            text: text.into(),
            ..Default::default()
        };
        let lines = vec![
            Line {
                end: Some(5.0),
                ..line(1.0, "夜燈一盞一盞亮起來")
            },
            line(25.0, "把 3 個句子留給明天"),
        ];
        let mut chinese = scene(s, Status::Ok, lines);
        shot(
            bench,
            &mut chinese,
            &format!("font-{font}-zh"),
            (520, 220),
            1.25,
            16.0,
        );
    }
}

/// 很多句的歌，看長視窗會不會太雜亂
fn long_song(texts: &[&str]) -> Vec<Line> {
    let line = |(i, text): (usize, &&str)| Line {
        time: 1.0 + i as f64 * 4.0,
        text: text.to_string(),
        ..Default::default()
    };
    texts
        .iter()
        .cycle()
        .take(12)
        .enumerate()
        .map(line)
        .collect()
}

/// 每一句都有翻譯和讀音的歌
fn noted() -> Vec<Line> {
    const NOTES: [(&str, &str); 4] = [
        (
            "窗外吹著一陣小小的風",
            "mado no soto ni chiisana kaze ga fuku",
        ),
        ("安靜的夜晚", "shizuka na yoru da"),
        ("我們走到明天早上吧", "ashita no asa made aruite ikou"),
        ("說聲再見，揮了揮手", "mata ne to te o futta"),
    ];
    let mut lines = long_song(&JAPANESE);
    for (line, (translation, roman)) in lines.iter_mut().zip(NOTES.iter().cycle()) {
        line.translation = Some(translation.to_string());
        line.roman = Some(roman.to_string());
    }
    lines
}

const CHINESE: [&str; 4] = [
    "夜燈一盞一盞亮起來",
    "把句子留給明天",
    "風吹過沒有關上的窗",
    "我們慢慢走回家",
];
const JAPANESE: [&str; 4] = [
    "窓の外に小さな風が吹く",
    "静かな夜だ",
    "明日の朝まで歩いていこう",
    "またねと手を振った",
];

#[test]
fn previews_of_long_windows() {
    let bench = &mut Bench::new();
    for (name, layout, css, words) in [
        ("classic", Layout::Classic, (600, 900), CHINESE),
        ("mincho", Layout::Mincho, (900, 420), JAPANESE),
    ] {
        for most in [3, 5, 0] {
            let s = Settings {
                max_lines: most,
                ..settings(layout, true)
            };
            let mut long = scene(s, Status::Ok, long_song(&words));
            shot(
                bench,
                &mut long,
                &format!("lines-{name}-{most}"),
                css,
                1.0,
                18.5,
            );
        }
        // 剛換到下一句 0.15 秒，後面的句子還沒跟上
        let s = Settings {
            motion: "follow".into(),
            ..settings(layout, true)
        };
        let mut long = scene(s, Status::Ok, long_song(&words));
        let photo = back(css, |_, _| [70, 80, 90]);
        for t in [15.0, 16.9, 17.01, 17.16] {
            let text = &bench.painter.text;
            let picture = long.picture(text, css, 1.0, false, START + t);
            save(
                &format!("follow-{name}"),
                css,
                &bench.render(&photo, &picture),
            );
        }
    }
}

#[test]
fn previews_of_fullscreen() {
    let bench = &mut Bench::new();
    let photo = |name: &str, paint: fn(f32, f32) -> [u8; 3]| {
        let size = (600, 600);
        save(name, size, &back(size, paint));
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/target/preview/");
        std::fs::read(format!("{folder}{name}.png")).unwrap()
    };
    let colorful = photo("art-colorful", |x, y| match (x < 300.0, y < 260.0) {
        (true, true) => [230, 90, 60],
        (false, true) => [250, 200, 90],
        (true, false) => [40, 90, 160],
        _ => [120, 40, 110],
    });
    let bright = photo("art-bright", |x, y| {
        if (x - 300.0).hypot(y - 300.0) < 120.0 {
            [220, 60, 60]
        } else {
            [255, 255, 255]
        }
    });
    let landscape = (1920, 1080);
    let portrait = (1080, 1920);
    let both = (Layout::Classic, CHINESE);
    for (name, art, css, (layout, words), side) in [
        ("side", Some(&colorful), landscape, both, true),
        ("plain", Some(&colorful), landscape, both, false),
        ("bright", Some(&bright), landscape, both, true),
        ("no-art", None, landscape, both, true),
        ("portrait", Some(&colorful), portrait, both, true),
        (
            "mincho",
            Some(&colorful),
            landscape,
            (Layout::Mincho, JAPANESE),
            true,
        ),
        (
            "mincho-portrait",
            Some(&colorful),
            portrait,
            (Layout::Mincho, JAPANESE),
            true,
        ),
    ] {
        let s = Settings {
            fullscreen: true,
            side_cover: side,
            ..settings(layout, true)
        };
        let mut full = scene(s, Status::Ok, long_song(&words));
        if let Some(art) = art {
            bench.painter.set_art(art);
            full.cover = Some(("示範曲".into(), "Demo".into()));
        }
        // 滑鼠剛動過，工具列還在
        full.point(Some((900.0, 500.0)), START + 18.0);
        shot(bench, &mut full, &format!("full-{name}"), css, 1.0, 18.5);
    }
}

#[test]
fn fullscreen_hides_its_controls() {
    let bench = Bench::new();
    let s = Settings {
        fullscreen: true,
        ..settings(Layout::Classic, true)
    };
    let mut full = scene(s, Status::Ok, long_song(&CHINESE));
    full.cover = Some(("示範曲".into(), "Demo".into()));
    let at = |full: &mut Scene, t: f64| {
        full.picture(&bench.painter.text, (1920, 1080), 1.0, false, START + t)
    };
    full.point(Some((900.0, 500.0)), START + 5.0);
    at(&mut full, 5.0);
    assert!(at(&mut full, 6.0).bar.is_some());
    // 一直停在同一個地方也算沒動
    full.point(Some((900.0, 500.0)), START + 8.5);
    at(&mut full, 8.5);
    assert!(at(&mut full, 9.0).bar.is_none() && full.idle(START + 9.0));
    full.point(Some((901.0, 500.0)), START + 9.1);
    assert!(!full.idle(START + 9.1));
}

#[test]
fn folding_the_cover_moves_everything_without_a_jump() {
    let bench = Bench::new();
    for (layout, words, full, size) in [
        (Layout::Classic, CHINESE, true, (1920, 1080)),
        (Layout::Classic, CHINESE, true, (1080, 1920)),
        (Layout::Mincho, JAPANESE, true, (1920, 1080)),
        (Layout::Mincho, JAPANESE, true, (1080, 1920)),
        (Layout::Classic, CHINESE, false, (900, 300)),
        (Layout::Mincho, JAPANESE, false, (340, 700)),
    ] {
        let name = format!("{layout:?} {size:?}");
        let s = Settings {
            fullscreen: full,
            ..settings(layout, true)
        };
        let set = |s: &mut Scene, open: bool| {
            (s.settings.side_cover, s.settings.window_cover) = (open, open);
        };
        let song = long_song(&words);
        let mut s = scene(s, Status::Ok, song);
        s.cover = Some(("示範曲".into(), "Demo".into()));
        set(&mut s, true);
        let at = |s: &mut Scene, t: f64| {
            let p = s.picture(&bench.painter.text, size, 1.0, false, START + t);
            let current = s.stage.rows[s.stage.current.unwrap()].text.clone();
            let line = p.texts.iter().filter(|t| t.text == current);
            let line = line.max_by(|a, b| a.paint.opacity.total_cmp(&b.paint.opacity));
            let line = line.unwrap();
            (
                line.at,
                line.paint.opacity,
                p.art.map(|a| (a.rect.x, a.rect.y)),
            )
        };
        // 同一句從 17 秒唱到 21 秒，中間不會換句
        for t in [17.0, 17.5, 18.0] {
            at(&mut s, t);
        }
        let open = at(&mut s, 18.1);
        assert!(open.2.is_some(), "{name}");

        // 收起到一半反悔，再收一次
        let mut last = open;
        for step in 0..150 {
            match step {
                0 | 25 => set(&mut s, false),
                12 => set(&mut s, true),
                _ => {}
            }
            let now = at(&mut s, 18.2 + step as f64 * 0.01);
            let gone = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
            let most = size.0.max(size.1) as f32 * 0.06;
            assert!(gone(now.0, last.0) < most, "{name} {step} {now:?} {last:?}");
            assert!(now.1 >= 0.35, "{name} {step} 歌詞不能消失");
            if let (Some(a), Some(b)) = (now.2, last.2) {
                assert!(gone(a, b) < most * 1.5, "{name} {step} {a:?} {b:?}");
            }
            last = now;
        }
        assert!(last.2.is_none() && last.1 == 1.0, "{name}");
        // 停下來的地方，和一開始就沒有封面時一樣
        let mut plain = scene(s.settings.clone(), Status::Ok, long_song(&words));
        for t in [17.0, 18.0] {
            at(&mut plain, t);
        }
        let still = at(&mut plain, 19.8);
        assert!(
            (last.0 .0 - still.0 .0).abs() < 0.1,
            "{name} {last:?} {still:?}"
        );
        assert!(
            (last.0 .1 - still.0 .1).abs() < 0.1,
            "{name} {last:?} {still:?}"
        );
        assert_ne!(open.0, last.0, "{name}");
    }
}

/// 唱到一半的那句，前緣每隔一下的樣子
#[test]
fn previews_of_waves() {
    let bench = &mut Bench::new();
    for (layout, words, size) in [
        (Layout::Classic, CHINESE, (420, 90)),
        (Layout::Mincho, JAPANESE, (90, 420)),
    ] {
        for material in ["plain", "glass"] {
            let s = Settings {
                material: material.into(),
                color: "#a5d8ff".into(),
                font_size: 40,
                max_lines: 1,
                ..settings(layout, true)
            };
            let mut s = scene(s, Status::Ok, long_song(&words));
            for (i, t) in [18.2, 18.4, 18.6].into_iter().enumerate() {
                let name = format!("wave-{layout:?}-{material}-{i}");
                shot(bench, &mut s, &name, size, 2.0, t);
            }
        }
    }
}

#[test]
fn the_wave_rests_at_both_ends_and_when_paused() {
    let bench = Bench::new();
    let mut s = scene(
        settings(Layout::Classic, true),
        Status::Ok,
        long_song(&CHINESE),
    );
    let mut at = |t: f64| {
        let p = s.picture(&bench.painter.text, (900, 300), 1.0, false, START + t);
        let now = p.texts.into_iter().find(|t| t.paint.dim == 1.0);
        now.map(|t| t.paint)
    };
    at(17.0);
    at(17.5);
    let (early, later) = (at(18.4).unwrap(), at(18.5).unwrap());
    assert!(early.wave[1] > 0.1 && early.wave != later.wave);
    // 唱完了，整句都要亮著
    assert_eq!(at(20.9).unwrap().wave, [0.0; 2]);
    for step in 0..40 {
        let paint = at(21.0 + step as f64 * 0.01);
        assert!(
            paint.is_none_or(|p| p.progress >= p.wave[1]),
            "還沒唱的字不能先亮"
        );
    }
}

#[test]
fn fullscreen_glass_refracts_its_own_background() {
    let bench = &mut Bench::new();
    let size = (1280, 720);
    let mut seen = Vec::new();
    for (name, color) in [("red", [230, 60, 50]), ("blue", [40, 90, 230])] {
        let art = format!("art-{name}");
        save(&art, (64, 64), &back((64, 64), |_, _| color));
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/target/preview/");
        let art = std::fs::read(format!("{folder}{art}.png")).unwrap();
        bench.painter.set_art(&art);
        for material in ["glass", "plain"] {
            let s = Settings {
                fullscreen: true,
                side_cover: false,
                material: material.into(),
                ..settings(Layout::Classic, true)
            };
            let mut s = scene(s, Status::Ok, long_song(&CHINESE));
            s.cover = Some(("示範曲".into(), "Demo".into()));
            for t in [16.0, 17.0] {
                s.picture(&bench.painter.text, size, 1.0, false, START + t);
            }
            let picture = s.picture(&bench.painter.text, size, 1.0, false, START + 18.0);
            let black = back(size, |_, _| [0; 3]);
            let out = bench.render(&black, &picture);
            save(&format!("full-glass-{name}-{material}"), size, &out);
            // 還沒唱到的字裡，偏紅和偏藍各有多少
            let tint: i64 = out.chunks_exact(4).map(|p| p[2] as i64 - p[0] as i64).sum();
            seen.push((out, tint));
        }
    }
    assert_ne!(seen[0].0, seen[1].0, "玻璃和一般要看得出不同");
    assert!(seen[0].1 > 0 && seen[2].1 < 0, "背景換了顏色，玻璃要跟著變");
}

#[test]
fn the_color_follows_the_cover_of_this_song_only() {
    let bench = Bench::new();
    let s = Settings {
        color: "cover".into(),
        ..settings(Layout::Classic, true)
    };
    let mut s = scene(s, Status::Ok, demo::lines());
    s.accent = [0.5, 0.9, 0.7];
    let at = |s: &mut Scene, t: f64| {
        let p = s.picture(&bench.painter.text, (900, 300), 1.0, false, START + t);
        p.color
    };
    assert_eq!(at(&mut s, 10.0), [1.0; 3], "還沒有封面");
    s.cover = Some(("示範曲".into(), "Demo".into()));
    at(&mut s, 10.1);
    let half = at(&mut s, 10.2);
    assert!(half[0] < 1.0 && half[0] > 0.5, "慢慢變過去 {half:?}");
    assert_eq!(at(&mut s, 11.0), s.accent);
    // 換歌後手上的還是上一首的封面，顏色先不動
    s.cover = Some(("上一首".into(), "Demo".into()));
    s.accent = [1.0, 0.2, 0.2];
    at(&mut s, 11.1);
    assert_eq!(at(&mut s, 12.0), [0.5, 0.9, 0.7]);
}

#[test]
fn notes_give_way_when_there_is_no_room() {
    // 視窗很矮時寧可不顯示翻譯，也不能把正在唱的那句縮小
    let bench = Bench::new();
    let shown = |s: Settings, size: (u32, u32)| {
        let mut s = scene(s, Status::Ok, noted());
        s.picture(&bench.painter.text, size, 1.0, false, START + 18.0);
        s.picture(&bench.painter.text, size, 1.0, false, START + 19.0)
            .texts
    };
    for layout in [Layout::Classic, Layout::Mincho] {
        let tight = match layout {
            Layout::Classic => (900, 62),
            Layout::Mincho => (74, 600),
        };
        let has = |texts: &[Text], words: &str| texts.iter().any(|t| t.text.contains(words));
        let on = settings(layout, true);
        let texts = shown(on.clone(), (900, 600));
        assert!(has(&texts, "窗外吹著"), "{layout:?}");
        assert!(!has(&texts, "mado"), "讀音預設關閉");
        let texts = shown(on.clone(), tight);
        assert!(has(&texts, "窓の外に"));
        assert!(!has(&texts, "窗外吹著"));
        assert!(texts.iter().all(|t| t.paint.scale > 0.71));
        let off = Settings {
            translation: false,
            roman: true,
            ..on
        };
        let texts = shown(off, (900, 600));
        assert!(!has(&texts, "窗外吹著") && has(&texts, "mado"));
    }
}

#[test]
fn previews_of_notes() {
    let bench = &mut Bench::new();
    for (name, layout, size, full) in [
        ("classic", Layout::Classic, (900, 300), false),
        ("mincho", Layout::Mincho, (420, 640), false),
        ("full", Layout::Classic, (1600, 900), true),
        ("full-mincho", Layout::Mincho, (1600, 900), true),
    ] {
        for material in ["plain", "glass"] {
            let s = Settings {
                roman: true,
                fullscreen: full,
                material: material.into(),
                ..settings(layout, false)
            };
            let mut s = scene(s, Status::Ok, noted());
            shot(
                bench,
                &mut s,
                &format!("notes-{name}-{material}"),
                size,
                1.0,
                18.6,
            );
        }
    }
}

#[test]
fn previews_of_covers() {
    let bench = &mut Bench::new();
    let photo = |x: f32, y: f32| [(x * 0.4) as u8, 90, (250.0 - y * 0.4) as u8];
    save("art-plain", (600, 600), &back((600, 600), photo));
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/target/preview/art-plain.png");
    bench.painter.set_art(&std::fs::read(folder).unwrap());
    for (name, layout, words, size, locked) in [
        ("classic", Layout::Classic, CHINESE, (900, 300), false),
        ("classic-low", Layout::Classic, CHINESE, (640, 96), true),
        ("classic-tall", Layout::Classic, CHINESE, (500, 620), false),
        ("mincho", Layout::Mincho, JAPANESE, (340, 700), false),
        ("mincho-wide", Layout::Mincho, JAPANESE, (700, 420), false),
        ("chinese", Layout::Mincho, CHINESE, (340, 700), true),
    ] {
        let s = Settings {
            window_cover: true,
            font_size: if size.1 < 100 { 26 } else { 32 },
            ..settings(layout, locked)
        };
        let mut s = scene(s, Status::Ok, long_song(&words));
        s.cover = Some(("示範曲".into(), "Demo".into()));
        shot(bench, &mut s, &format!("window-{name}"), size, 1.25, 18.5);
    }
    // 收到一半
    let s = Settings {
        fullscreen: true,
        ..settings(Layout::Classic, true)
    };
    let mut s = scene(s, Status::Ok, long_song(&CHINESE));
    s.cover = Some(("示範曲".into(), "Demo".into()));
    let size = (1920, 1080);
    for t in [17.0, 18.0] {
        s.picture(&bench.painter.text, size, 1.0, false, START + t);
    }
    s.settings.side_cover = false;
    s.picture(&bench.painter.text, size, 1.0, false, START + 18.1);
    let half = s.picture(&bench.painter.text, size, 1.0, false, START + 18.16);
    let dark = back(size, |_, _| [40, 40, 40]);
    save("full-folding", size, &bench.render(&dark, &half));
}

#[test]
fn hiding_for_another_program_respects_what_the_user_did() {
    let mut o = Others::default();
    assert_eq!(o.step(true, true, true), Step::Hide);
    assert_eq!(o.step(true, true, false), Step::Stay);
    assert_eq!(o.step(false, true, false), Step::Show);

    // 全螢幕期間自己叫出來，就不再藏，結束時也不用動
    assert_eq!(o.step(true, true, true), Step::Hide);
    assert_eq!(o.step(true, true, true), Step::Stay);
    // 之後又自己藏起來，結束時不能擅自打開
    assert_eq!(o.step(true, true, false), Step::Stay);
    assert_eq!(o.step(false, true, false), Step::Stay);

    // 本來就藏著的不要打開；中途改成照常顯示要馬上恢復
    assert_eq!(o.step(true, true, false), Step::Stay);
    assert_eq!(o.step(false, true, false), Step::Stay);
    assert_eq!(o.step(true, true, true), Step::Hide);
    assert_eq!(o.step(true, false, false), Step::Show);
}

#[test]
fn the_chosen_direction_wins_over_the_language() {
    let line = |text: &str| Line {
        text: text.into(),
        ..Default::default()
    };
    let (japanese, chinese) = ([line("静かな夜だ")], [line("把句子留給明天")]);
    let (v, h) = (Layout::Mincho, Layout::Classic);
    for (direction, expected) in [
        ("auto", [v, h, h]),
        ("vertical", [v, v, v]),
        ("horizontal", [h, h, h]),
    ] {
        let songs: [&[Line]; 3] = [&japanese, &chinese, &[]];
        assert_eq!(songs.map(|s| wanted_layout(direction, s, h)), expected);
    }
}

#[test]
fn each_song_and_version_keeps_its_own_time() {
    let mut leads = std::collections::HashMap::new();
    for _ in 0..3 {
        adjust_lead(&mut leads, "甲|1".into(), Some(0.1));
    }
    adjust_lead(&mut leads, "甲|2".into(), Some(-0.1));
    assert_eq!((leads["甲|1"], leads["甲|2"]), (0.3, -0.1));
    adjust_lead(&mut leads, "甲|1".into(), None);
    adjust_lead(&mut leads, "甲|2".into(), Some(0.1));
    assert!(leads.is_empty(), "回到零的不用留著");

    // 所有歌的基準和這首的加在一起
    let bench = Bench::new();
    let mut s = scene(
        settings(Layout::Classic, true),
        Status::Ok,
        long_song(&CHINESE),
    );
    (s.settings.lead, s.song_lead) = (1.5, 3.0);
    s.picture(&bench.painter.text, (900, 300), 1.0, false, START + 5.0);
    // 第二句從第 5 秒開始，第三句從第 9 秒；前面有一格間奏
    let now = s.stage.current.unwrap();
    assert_eq!(s.stage.rows[now].line.time, 9.0);
}

#[test]
fn a_long_break_shows_dots() {
    // 間奏時沒有字可唱，畫面留白會像當掉
    let bench = Bench::new();
    let line = |time: f64, end: f64, text: &str| Line {
        time,
        end: Some(end),
        text: text.into(),
        ..Default::default()
    };
    let lines = vec![line(1.0, 5.0, "前面"), line(25.0, 28.0, "後面")];
    let mut s = scene(settings(Layout::Classic, true), Status::Ok, lines);
    let picture = s.picture(&bench.painter.text, (900, 300), 1.0, false, START + 15.0);
    let dots = picture.texts.iter().find(|t| t.text == "●●●").unwrap();
    assert_eq!(dots.paint.opacity, 1.0);
    assert!(
        (1.0..2.0).contains(&dots.paint.progress),
        "唱到一半時亮到第二點"
    );
}

#[test]
fn the_greeting_makes_way_for_the_lyrics() {
    // 招呼沒退場的話，更新完就看不到歌詞了
    let bench = &mut Bench::new();
    for (layout, lines, name, size) in [
        (Layout::Classic, demo::lines(), "greeting", (900, 300)),
        (Layout::Mincho, japanese(), "greeting-mincho", (340, 700)),
    ] {
        let mut s = scene(settings(layout, true), Status::Ok, lines);
        s.greet("已更新到 1.4.0".into(), START + 9.0);
        shot(bench, &mut s, name, size, 1.0, 11.2);
        let mut at = |t: f64| {
            let p = s.picture(&bench.painter.text, size, 1.0, false, START + t);
            let greets = p.texts.iter().any(|t| t.text.contains("已更新到"));
            (greets, p.texts.len())
        };
        assert_eq!(at(11.3), (true, 1), "招呼時不能和歌詞疊在一起");
        at(13.0);
        let (greets, lines) = at(14.0);
        assert!(!greets && lines > 0);
        assert!(!s.moving(START + 40.0) || s.stage.moving(START + 40.0));
    }
}

#[test]
fn a_still_picture_is_not_drawn_again() {
    // 暫停時每秒看好幾次；畫面沒變卻重畫會一直耗電
    let bench = Bench::new();
    let mut s = scene(settings(Layout::Classic, false), Status::Ok, demo::lines());
    let paused = Snapshot {
        title: "示範曲".into(),
        artist: "Demo".into(),
        position: 11.0,
        duration: demo::DURATION,
        updated_at: START * 1000.0,
        playing: false,
        ..Default::default()
    };
    s.tracker.update(Some(&paused), START * 1000.0);
    let mut at = |t: f64| s.picture(&bench.painter.text, (900, 300), 1.0, false, START + t);
    at(0.0);
    at(1.0);
    assert_eq!(at(3.0), at(4.0));
    // 簡潔和戰術介面切換後也一樣
    assert!(!at(4.0).decor.is_empty());
    s.settings.tactical = false;
    let mut at = |t: f64| s.picture(&bench.painter.text, (900, 300), 1.0, false, START + t);
    for i in 0..80 {
        at(5.0 + i as f64 * 0.1);
    }
    let still = at(20.0);
    assert_eq!(still, at(21.0));
    assert!(still.decor.is_empty() && !still.sharp);
}

fn island(change: impl Fn(&mut Settings)) -> Settings {
    let mut s = Settings {
        island: true,
        ..settings(Layout::Classic, false)
    };
    change(&mut s);
    s
}

const CANVAS: (u32, u32) = (780, 300);

/// 從 from 走到 to，每 10 毫秒一張
fn walk(
    bench: &Bench,
    s: &mut Scene,
    size: (u32, u32),
    (from, to): (f64, f64),
    mut look: impl FnMut(&Scene, &Picture, f64),
) {
    for i in 0..=((to - from) * 100.0).round() as usize {
        let t = from + i as f64 / 100.0;
        let picture = s.picture(&bench.painter.text, size, 1.0, false, START + t);
        look(s, &picture, t);
    }
}

#[test]
fn the_island_opens_under_the_mouse_and_never_jumps() {
    let bench = Bench::new();
    let mut s = scene(island(|_| {}), Status::Ok, noted());
    let mut last = None;
    let mut smooth = |s: &Scene, p: &Picture, t: f64| {
        let r = s.island.rect;
        assert!(
            r.x > 0.0 && r.x + r.w < 780.0 && r.y + r.h < 300.0,
            "{t} {r:?}"
        );
        assert!((r.x + r.w / 2.0 - 390.0).abs() < 0.01, "要一直在正中間");
        assert_eq!(p.frame.unwrap().0.w, r.w);
        // 按鈕不能比邊框早出現，也不能比邊框晚走
        // 鎖定時的解鎖按鈕本來就在島的外面
        let inside = |b: &&Bar| b.opacity > 0.05 && b.buttons.len() > 1;
        if let Some(bar) = p.bar.as_ref().filter(inside) {
            let b = bar.rect;
            assert!(
                b.x >= r.x && b.x + b.w <= r.x + r.w && b.y > r.y && r.h > 60.0,
                "{t} {b:?} {r:?}"
            );
        }
        if let Some((w, h)) = last.replace((r.w, r.h)) {
            // 突然變大小就不是動畫了
            let (dw, dh): (f32, f32) = (r.w - w, r.h - h);
            assert!(dw.abs() < 60.0 && dh.abs() < 25.0, "{t}：{dw} {dh}");
        }
    };
    walk(&bench, &mut s, CANVAS, (0.0, 6.4), &mut smooth);
    let small = s.island.rect;
    let words = |s: &mut Scene, t: f64| {
        let p = s.picture(&bench.painter.text, CANVAS, 1.0, false, START + t);
        let seen = p.texts.iter().filter(|t| t.paint.opacity > 0.3);
        (
            seen.map(|t| t.text.clone()).collect::<Vec<_>>(),
            p.bar.is_some(),
        )
    };
    // 平常只有目前這句，也沒有按鈕
    assert_eq!(words(&mut s, 6.4), (vec![JAPANESE[1].to_string()], false));

    // 只是經過的不展開
    s.point(Some((390.0, small.y + 10.0)), START + 6.4);
    walk(&bench, &mut s, CANVAS, (6.4, 6.45), &mut smooth);
    s.point(None, START + 6.45);
    walk(&bench, &mut s, CANVAS, (6.45, 6.7), &mut smooth);
    assert_eq!(s.island.rect.h, small.h);

    s.point(Some((390.0, small.y + 10.0)), START + 6.7);
    walk(&bench, &mut s, CANVAS, (6.7, 7.8), &mut smooth);
    assert!(s.island.rect.h > small.h + 60.0);
    let (texts, bar) = words(&mut s, 7.8);
    assert!(
        bar && texts.len() == 3 && texts[2] == JAPANESE[2],
        "{texts:?}"
    );
    // 按鈕都在島裡面，而且有回到歌詞視窗的
    let r = s.island.rect;
    for (tool, b, _) in &s.toolbar.buttons {
        let inside = b.x > r.x && b.x + b.w < r.x + r.w && b.y > r.y && b.y + b.h < r.y + r.h;
        assert!(inside, "{tool:?} {b:?} {r:?}");
    }
    assert!(s.toolbar.buttons.iter().any(|b| b.0 == Tool::Undock));

    s.point(None, START + 7.8);
    walk(&bench, &mut s, CANVAS, (7.8, 8.9), &mut smooth);
    assert!((s.island.rect.h - small.h).abs() < 0.5);

    // 鎖定後不會擋住滑鼠，也不展開
    s.settings.locked = true;
    s.point(Some((390.0, small.y + 10.0)), START + 8.9);
    walk(&bench, &mut s, CANVAS, (8.9, 9.8), &mut smooth);
    assert!(!s.on_island() && s.island.rect.h < small.h + 1.0);

    // 鎖定時停久了會有解鎖按鈕；其他程式全螢幕時不出現，解鎖了也點不到
    assert!(s.unlock.visible());
    s.yielding = true;
    walk(&bench, &mut s, CANVAS, (9.8, 10.8), &mut smooth);
    assert!(!s.unlock.visible() && !s.on_unlock());

    // 沒鎖定但其他程式全螢幕時，一樣穿透、不展開
    s.settings.locked = false;
    walk(&bench, &mut s, CANVAS, (10.8, 11.8), &mut smooth);
    assert!(!s.on_island() && s.island.rect.h < small.h + 1.0);
    // 離開全螢幕就恢復
    s.yielding = false;
    walk(&bench, &mut s, CANVAS, (11.8, 12.8), &mut smooth);
    assert!(s.on_island() && s.island.rect.h > small.h + 60.0);
}

#[test]
fn the_island_hides_only_as_chosen() {
    let bench = Bench::new();
    // 第一句 1 秒開始，最後一句唱到 4 秒，之後都沒有歌詞
    let lines = || {
        vec![Line {
            time: 1.0,
            end: Some(4.0),
            text: "唱完就沒有了".into(),
            ..Default::default()
        }]
    };
    for (hide, singing, after) in [
        ("never", true, true),
        ("idle", true, false),
        ("always", false, false),
    ] {
        let s = island(|s| s.island_hide = hide.into());
        let mut s = scene(s, Status::Ok, lines());
        // 只看得到一條邊也算收起來
        let out = |s: &Scene| s.island.rect.y + s.island.rect.h > 10.0;
        walk(&bench, &mut s, CANVAS, (0.8, 3.0), |_, _, _| {});
        assert_eq!(out(&s), singing, "{hide}");
        walk(&bench, &mut s, CANVAS, (3.0, 12.0), |_, _, _| {});
        assert_eq!(out(&s), after, "{hide}");
        // 滑鼠碰到螢幕上緣就回來，離開後再收上去
        s.point(Some((390.0, 0.0)), START + 12.0);
        walk(&bench, &mut s, CANVAS, (12.0, 13.0), |_, _, _| {});
        assert!(out(&s), "{hide}");
        s.point(None, START + 13.0);
        walk(&bench, &mut s, CANVAS, (13.0, 15.0), |_, _, _| {});
        assert_eq!(out(&s), after, "{hide}");
    }
}

#[test]
fn previews_of_the_island() {
    let bench = &mut Bench::new();
    let cover = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png")).unwrap();
    let sunset = cover_file("art-sunset", sunset_cover);
    for (name, style, shape, hover, tactical) in [
        ("rest", "black", "pill", false, true),
        ("open", "black", "pill", true, true),
        ("plain", "black", "pill", true, false),
        ("clear", "clear", "round", true, true),
        ("cover", "cover", "notch", true, true),
        ("notch", "black", "notch", false, true),
        ("none", "none", "pill", false, true),
        ("soft-rest", "black", "pill", false, true),
        ("soft-open", "black", "pill", true, true),
        ("soft-clear", "clear", "pill", true, true),
        ("soft-clear-rest", "clear", "pill", false, true),
        ("soft-notch", "cover", "notch", true, true),
        ("soft-none", "none", "pill", false, true),
    ] {
        let s = island(|s| {
            (s.island_style, s.island_shape) = (style.into(), shape.into());
            (s.tactical, s.roman) = (tactical, true);
            s.soft = name.starts_with("soft");
        });
        let mut s = scene(s, Status::Ok, noted());
        s.cover = Some(("示範曲".into(), "Demo".into()));
        bench
            .painter
            .set_art(if s.settings.soft { &sunset } else { &cover });
        if hover {
            s.point(Some((390.0, 20.0)), START + 4.0);
        }
        for i in 0..20 {
            let t = START + 5.0 + i as f64 * 0.1;
            s.picture(&bench.painter.text, (975, 375), 1.25, false, t);
        }
        shot(bench, &mut s, &format!("island-{name}"), CANVAS, 1.25, 10.0);
    }
}

#[test]
fn every_mode_wears_the_same_marks() {
    let bench = Bench::new();
    let has = |p: &Picture, on: Anchor| {
        let sheets = p.decor.iter().filter(|s| s.on == on);
        sheets.map(|s| s.marks.len()).sum::<usize>()
    };
    let words = |p: &Picture| {
        let marks = p.decor.iter().flat_map(|s| &s.marks);
        let words = marks.filter_map(|m| match m {
            Mark::Word { text, .. } => Some(text.clone()),
            _ => None,
        });
        words.collect::<Vec<_>>()
    };
    let label = "NOW PLAYING".to_string();
    for mode in ["window", "full", "island"] {
        let (p, ..) = looks(&bench, mode, 18.5);
        assert!(has(&p, Anchor::Frame) > 0, "{mode} 沒有邊框");
        assert!(has(&p, Anchor::Time) > 0, "{mode} 沒有時間軸");
        assert!(has(&p, Anchor::Line) > 0, "{mode} 沒有標出目前這句");
        assert!(p.sharp, "{mode} 不是直角");
        // 時間軸取代了工具列的進度線
        assert!(p.bar.is_none_or(|b| b.track == 0.0), "{mode}");
    }
    assert!(words(&looks(&bench, "window", 18.5).0).contains(&label));
    assert!(words(&looks(&bench, "full", 18.5).0).contains(&label));

    // 靈動島平常只有一行，展開才寫標籤；改回簡潔就恢復圓角
    let mut s = scene(island(|_| {}), Status::Ok, noted());
    let mut last = Picture::default();
    walk(&bench, &mut s, CANVAS, (4.0, 6.0), |_, p, _| {
        last = p.clone()
    });
    assert!(words(&last).is_empty() && last.cut > 0.0);
    s.point(Some((390.0, 20.0)), START + 6.0);
    walk(&bench, &mut s, CANVAS, (6.0, 7.5), |_, p, _| {
        last = p.clone()
    });
    assert!(words(&last).contains(&label));
    s.settings.tactical = false;
    walk(&bench, &mut s, CANVAS, (7.5, 9.0), |_, p, _| {
        last = p.clone()
    });
    assert!(last.decor.is_empty() && last.cut == 0.0 && !last.sharp);
    assert!(last.frame.unwrap().1 > 10.0 && last.bar.unwrap().track == 1.0);
}

#[test]
fn the_soft_look_is_round_and_marks_the_same_things() {
    let bench = &mut Bench::new();
    let cover = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png")).unwrap();
    bench.painter.set_art(&cover);
    let has = |p: &Picture, on: Anchor| p.decor.iter().any(|s| s.on == on);
    for (mode, css, hover) in [
        ("window", (900, 300), false),
        ("full", (1920, 1080), false),
        ("island", CANVAS, true),
    ] {
        let mut s = Settings {
            soft: true,
            fullscreen: mode == "full",
            island: mode == "island",
            ..settings(Layout::Classic, false)
        };
        s.window_cover = true;
        let mut s = scene(s, Status::Ok, noted());
        s.cover = Some(("示範曲".into(), "Demo".into()));
        if hover {
            s.point(Some((390.0, 20.0)), START + 6.0);
        }
        let mut last = Picture::default();
        walk(bench, &mut s, css, (6.0, 9.0), |_, p, _| last = p.clone());
        for on in [Anchor::Head, Anchor::Time, Anchor::Foot, Anchor::Line] {
            assert!(has(&last, on), "{mode} 少了 {on:?}");
        }
        assert!(!last.sharp && last.cut == 0.0 && last.soft == 1.0, "{mode}");
        let art = last.art.expect("要有封面");
        assert!(art.round > 0.05 && art.opacity == 1.0, "{mode}");
        // 換成戰術介面後回到直角，兩種線條不會留在一起
        let marks = last.decor.len();
        s.settings.soft = false;
        walk(bench, &mut s, css, (9.0, 10.5), |_, p, _| last = p.clone());
        assert!(last.sharp && last.soft == 0.0 && marks > 0, "{mode}");
        let lines = last.decor.iter().filter(|d| d.on == Anchor::Line);
        assert_eq!(lines.count(), 1, "{mode}");
    }
}

#[test]
fn soft_glass_shows_the_desktop_only_where_it_can() {
    let ask = |change: &dyn Fn(&mut Settings)| {
        let mut s = Settings {
            soft: true,
            ..settings(Layout::Classic, false)
        };
        change(&mut s);
        Scene::new(s).behind_glass()
    };
    assert!(ask(&|_| {}));
    // 沒有底色、占滿螢幕和黑色的靈動島都不用擷取後面
    assert!(!ask(&|s| (s.locked, s.locked_backdrop) = (true, 0.0)));
    assert!(ask(&|s| (s.locked, s.locked_backdrop) = (true, 0.4)));
    assert!(!ask(&|s| s.fullscreen = true));
    assert!(!ask(&|s| s.island = true));
    assert!(ask(&|s| (s.island, s.island_style) = (true, "clear".into())));
    assert!(!ask(&|s| s.tactical = false));
}

#[test]
fn soft_glass_changes_modes_without_losing_the_line() {
    let bench = &mut Bench::new();
    let cover = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png")).unwrap();
    bench.painter.set_art(&cover);
    let screen = (1920, 1080);
    let photo = back(screen, |_, _| [70, 80, 90]);
    let look = |mode: &str| {
        let s = Settings {
            soft: true,
            window_cover: true,
            fullscreen: mode == "full",
            island: mode == "island",
            ..settings(Layout::Classic, true)
        };
        let (size, at) = match mode {
            "island" => (CANVAS, (570, 0)),
            "full" => (screen, (0, 0)),
            _ => ((900, 300), (510, 640)),
        };
        let s = Settings {
            locked_backdrop: 0.78,
            ..s
        };
        let mut s = scene(s, Status::Ok, noted());
        s.cover = Some(("示範曲".into(), "Demo".into()));
        let mut last = Picture::default();
        walk(bench, &mut s, size, (6.0, 8.0), |_, p, _| last = p.clone());
        (last, at, s.line())
    };
    let looks = ["window", "island", "full"].map(|m| (m, look(m)));
    let mut stages = Vec::new();
    for (from, to) in [(0, 1), (1, 2), (2, 0)] {
        let ((a_name, (a, a_at, line)), (b_name, (b, b_at, _))) = (&looks[from], &looks[to]);
        for i in 0..=20 {
            let shot = |picture, at: &(i32, i32)| morph::Shot {
                picture,
                at: *at,
                line,
            };
            let measure = |t: &Text| bench.painter.text.measure(&t.text, &t.style).unwrap();
            let k = i as f32 / 20.0;
            let p = morph::blend(&shot(a, a_at), &shot(b, b_at), screen, k, measure);
            let sung = p.texts.iter().filter(|t| t.text == *line);
            let most = sung.map(|t| t.paint.opacity).fold(0.0, f32::max);
            assert!(most > 0.9, "{a_name} {b_name} {i}：{most}");
            assert!(p.art.is_some_and(|a| a.opacity > 0.9), "{a_name} {b_name}");
            // 玻璃邊緣的亮線一直貼著框，圓角也一樣
            let (frame, round) = p.frame.unwrap();
            let rims = p.decor.iter().filter(|s| s.on == Anchor::Frame);
            for m in rims.flat_map(|s| &s.marks) {
                let Mark::Fill {
                    rect, radius, line, ..
                } = m
                else {
                    continue;
                };
                if *line > 0.0 {
                    let off = (rect.w + 1.0 - frame.w).abs() + (rect.h + 1.0 - frame.h).abs();
                    assert!(off < 0.01, "{a_name} {b_name} {i}：{rect:?} {frame:?}");
                    assert!((radius + 0.5 - round).abs() < 0.01 || round < 0.5);
                }
            }
            if i % 5 == 0 && i < 20 {
                stages.push((format!("soft-morph-{a_name}-{b_name}-{}", i / 5), p));
            }
        }
    }
    for (name, p) in stages {
        save(&name, screen, &bench.render(&photo, &p));
    }
}

/// 三種樣子在同一個螢幕上的位置和畫面
fn looks(bench: &Bench, mode: &str, t: f64) -> (Picture, (i32, i32), String) {
    let (s, size, at) = match mode {
        "island" => (island(|_| {}), CANVAS, (570, 0)),
        "full" => (
            Settings {
                fullscreen: true,
                ..settings(Layout::Classic, true)
            },
            (1920, 1080),
            (0, 0),
        ),
        _ => (settings(Layout::Classic, false), (900, 300), (510, 700)),
    };
    let mut s = scene(s, Status::Ok, long_song(&CHINESE));
    s.cover = Some(("示範曲".into(), "Demo".into()));
    let text = &bench.painter.text;
    s.picture(text, size, 1.0, false, START + t - 2.0);
    s.picture(text, size, 1.0, false, START + t - 1.0);
    let picture = s.picture(text, size, 1.0, false, START + t);
    (picture, at, s.line())
}

#[test]
fn changing_modes_carries_the_line_across_without_a_jump() {
    let bench = &mut Bench::new();
    let cover = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png")).unwrap();
    bench.painter.set_art(&cover);
    let screen = (1920, 1080);
    let photo = back(screen, |_, _| [70, 80, 90]);
    for (from, to) in [("window", "island"), ("island", "full"), ("full", "window")] {
        let (a, a_at, line) = looks(bench, from, 18.5);
        let (b, b_at, other) = looks(bench, to, 18.5);
        assert_eq!(line, other);
        let measure = |t: &Text| bench.painter.text.measure(&t.text, &t.style).unwrap();
        let at = |k: f32| {
            let shot = |picture, at| morph::Shot {
                picture,
                at,
                line: &line,
            };
            morph::blend(&shot(&a, a_at), &shot(&b, b_at), screen, k, measure)
        };
        // 正在唱的那句在螢幕上的中心和字有多大
        let sung = |p: &Picture, (x, y): (i32, i32)| {
            let all = p.texts.iter().filter(|t| t.text == line);
            let t = all
                .max_by(|a, b| a.paint.opacity.total_cmp(&b.paint.opacity))
                .unwrap();
            assert!(t.paint.opacity > 0.9, "正在唱的那句不能消失");
            let (w, h) = measure(t);
            let k = t.paint.scale;
            let middle = (
                x as f32 + t.at.0 + w * k / 2.0,
                y as f32 + t.at.1 + h * k / 2.0,
            );
            (middle.0, middle.1, t.style.size * k)
        };
        let near = |a: (f32, f32, f32), b: (f32, f32, f32), most: f32| {
            let far = (a.0 - b.0).hypot(a.1 - b.1);
            assert!(
                far < most && (a.2 - b.2).abs() < 1.0f32.max(most * 0.2),
                "{a:?} {b:?}"
            );
        };
        // 頭尾和原本的畫面接得起來
        near(sung(&at(0.0), (0, 0)), sung(&a, a_at), 1.0);
        near(sung(&at(1.0), (0, 0)), sung(&b, b_at), 1.0);
        let frame = |p: &Picture| p.frame.unwrap().0;
        let own = b.frame.map_or(b.size.0 as f32, |f| f.0.w);
        assert!((frame(&at(1.0)).w - own).abs() < 0.5);
        for i in 0..100 {
            let (p, q) = (at(i as f32 / 100.0), at((i + 1) as f32 / 100.0));
            near(sung(&p, (0, 0)), sung(&q, (0, 0)), 14.0);
        }
        // 第一張蓋上去時，工具列和角框也要在
        let start = at(0.0);
        assert_eq!(start.bar.is_some(), a.bar.is_some());
        assert_eq!(start.corners.0, a.corners.0);
        assert!(at(0.5).bar.is_none() && at(0.5).corners.0 == 0.0);
        // 兩邊都有的那些句子只是換位置，途中不能一起變淡，看起來會像閃一下
        let strength = |p: &Picture, words: &str| -> f32 {
            let all = p.texts.iter().filter(|t| t.text == words);
            all.map(|t| t.paint.opacity).sum()
        };
        for t in a.texts.iter().filter(|t| t.text != line) {
            let (x, y) = (strength(&a, &t.text), strength(&b, &t.text));
            for i in 0..=100 {
                let now = strength(&at(i as f32 / 100.0), &t.text);
                assert!(now > x.min(y) - 0.01, "{from} {to} {i} {}：{now}", t.text);
            }
        }
        // 途中的箭頭和斜線只有一組，時間軸也走在一起
        for i in 1..20 {
            let p = at(i as f32 / 20.0);
            let lines = p.decor.iter().filter(|s| s.on == Anchor::Line);
            assert_eq!(lines.count(), 1, "{from} {to} {i}");
            let tracks = p.decor.iter().filter(|s| s.on == Anchor::Time);
            let tracks: Vec<Rect> = tracks
                .filter_map(|s| match s.marks[0] {
                    Mark::Fill { rect, .. } => Some(rect),
                    _ => None,
                })
                .collect();
            for t in &tracks {
                assert!(
                    (t.y - tracks[0].y).abs() < 2.0,
                    "{from} {to} {i} {tracks:?}"
                );
            }
        }
        let pictures = [0.0, 0.25, 0.5, 0.75].map(at);
        for (i, p) in pictures.iter().enumerate() {
            let name = format!("morph-{from}-{to}-{i}");
            save(&name, screen, &bench.render(&photo, p));
        }
    }
}

#[test]
fn full_screen_moves_one_picture_not_two() {
    let bench = &mut Bench::new();
    let cover = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png")).unwrap();
    bench.painter.set_art(&cover);
    let screen = (1920, 1080);
    let photo = back(screen, |_, _| [70, 80, 90]);
    let look = |full: bool, size: (u32, u32)| {
        let s = Settings {
            tactical: true,
            fullscreen: full,
            side_cover: true,
            window_cover: true,
            translation: true,
            roman: true,
            ..settings(Layout::Classic, true)
        };
        let mut s = scene(s, Status::Ok, noted());
        s.cover = Some(("示範曲".into(), "Demo".into()));
        let text = &bench.painter.text;
        for t in [8.0, 9.0] {
            s.picture(text, size, 1.0, false, START + t);
        }
        let p = s.picture(text, size, 1.0, false, START + 10.0);
        (p, s.line())
    };
    let (small, line) = look(false, (1100, 500));
    let (full, _) = look(true, screen);
    let measure = |t: &Text| bench.painter.text.measure(&t.text, &t.style).unwrap();
    let mut stages = Vec::new();
    for (name, a, a_at, b, b_at) in [
        ("grow", &small, (400, 300), &full, (0, 0)),
        ("shrink", &full, (0, 0), &small, (400, 300)),
    ] {
        let at = |k: f32| {
            let shot = |picture, at| morph::Shot {
                picture,
                at,
                line: &line,
            };
            morph::blend(&shot(a, a_at), &shot(b, b_at), screen, k, measure)
        };
        let both: Vec<_> = a
            .texts
            .iter()
            .filter(|t| b.texts.iter().any(|o| o.text == t.text))
            .collect();
        assert!(both.len() >= 3, "{name}：兩邊都有的字只有 {}", both.len());
        for i in 1..20 {
            let p = at(i as f32 / 20.0);
            for t in &both {
                let all = |p: &Picture| {
                    let same = p.texts.iter().filter(|o| o.text == t.text);
                    same.filter(|o| o.paint.opacity > 0.0).count()
                };
                let most = all(a).max(all(b));
                assert!(all(&p) <= most, "{name} {i}：「{}」有兩份", t.text);
            }
            // 只有全螢幕才有的句子也要和目前這句對齊，不能疊到別句
            let lyrics: Vec<(f32, f32, f32)> = {
                let sung = p.texts.iter().filter(|t| t.paint.opacity > 0.0);
                let sung = sung.filter(|t| t.paint.fade != [0.0; 4]);
                let mut all: Vec<_> = sung
                    .map(|t| {
                        let ((w, h), z) = (measure(t), t.paint.scale);
                        (t.at.0 + w * z / 2.0, t.at.1, t.at.1 + h * z)
                    })
                    .collect();
                all.sort_by(|a, b| a.1.total_cmp(&b.1));
                all
            };
            assert!(lyrics.len() > 3);
            for pair in lyrics.windows(2) {
                let (x, y) = (pair[0], pair[1]);
                assert!((x.0 - y.0).abs() < 4.0, "{name} {i}：沒有置中 {lyrics:?}");
                assert!(y.1 > x.2 - 6.0, "{name} {i}：疊在一起 {lyrics:?}");
            }
            // 封面角框只有一組，而且貼著封面；箭頭也只有一個
            let art = p.art.unwrap().rect;
            let frames = p.decor.iter().filter(|s| s.on == Anchor::Art);
            let corners: Vec<Rect> = frames
                .filter_map(|s| match s.marks[0] {
                    Mark::Fill { rect, .. } => Some(rect),
                    _ => None,
                })
                .collect();
            assert_eq!(corners.len(), 1);
            let arrows = p.decor.iter().filter(|s| s.on == Anchor::Line);
            assert_eq!(arrows.count(), 1);
            for c in corners {
                let (dx, dy) = (art.x - c.x, art.y - c.y);
                let most = art.w * 0.05;
                assert!(
                    (0.0..most).contains(&dx) && (0.0..most).contains(&dy),
                    "{name} {i}：{art:?} {c:?}"
                );
            }
        }
        stages.push((name, [0.0, 0.25, 0.5, 0.75, 1.0].map(at)));
    }
    for (name, pictures) in stages {
        for (i, p) in pictures.iter().enumerate() {
            let name = format!("full-{name}-{i}");
            save(&name, screen, &bench.render(&photo, p));
        }
    }
}

#[test]
fn glass_turns_plain_little_by_little() {
    let bench = &mut Bench::new();
    let size = (900, 300);
    let photo = back(size, |x, y| [(x * 0.28) as u8, (y * 0.8) as u8, 150]);
    // 視窗折射後面的桌面，占滿螢幕時折射自己的背景
    for full in [false, true] {
        let look = |material: &str, glass: bool| {
            let mut s = scene(
                Settings {
                    material: material.into(),
                    fullscreen: full,
                    side_cover: false,
                    ..settings(Layout::Classic, true)
                },
                Status::Ok,
                long_song(&CHINESE),
            );
            let text = &bench.painter.text;
            for t in [16.5, 17.5] {
                s.picture(text, size, 1.0, glass, START + t);
            }
            let p = s.picture(text, size, 1.0, glass, START + 18.5);
            (p, s.line())
        };
        let (a, line) = look("glass", !full);
        let (b, _) = look("plain", false);
        assert!(a.texts.iter().all(|t| t.paint.glass) && a.refract == full);
        // 每一張和前一張平均差多少，頭尾是原本的畫面
        let mut gaps = |a: &Picture, b: &Picture| {
            bench.look(&photo, size);
            let steps = 40;
            let mut drawn = vec![bench.render(&photo, a)];
            for i in 0..=steps {
                let k = i as f32 / steps as f32;
                let text = &bench.painter.text;
                let measure = |t: &Text| text.measure(&t.text, &t.style).unwrap();
                let [x, y] = [a, b].map(|picture| morph::Shot {
                    picture,
                    at: (0, 0),
                    line: &line,
                });
                let p = morph::blend(&x, &y, size, k, measure);
                drawn.push(bench.render(&photo, &p));
            }
            drawn.push(bench.render(&photo, b));
            let gap = |a: &[u8], b: &[u8]| {
                let sum: u64 = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as u64).sum();
                sum as f64 / a.len() as f64
            };
            let each: Vec<f64> = drawn.windows(2).map(|p| gap(&p[0], &p[1])).collect();
            (gap(&drawn[0], &drawn[drawn.len() - 1]), each)
        };
        let (whole, each) = gaps(&a, &b);
        // 途中字本來就在移動，所以和兩邊都是一般樣式的時候比
        let (_, moving) = gaps(&b, &b);
        println!("{full}：頭尾差 {whole:.2}，每張 {each:.2?}，只有移動 {moving:.2?}");
        assert!(whole > 0.3, "玻璃和一般要看得出不同");
        assert!(each[0] < whole * 0.1, "動畫第一張要和原本一樣");
        assert!(each[each.len() - 1] < whole * 0.1, "最後一張也是");
        for (i, (now, moving)) in each.iter().zip(&moving).enumerate() {
            assert!(
                *now < moving * 1.5 + whole * 0.25,
                "第 {i} 張突然變了：{now} {moving}"
            );
        }
    }
}

#[test]
fn a_new_song_slides_in_while_the_old_one_leaves() {
    let bench = Bench::new();
    let mut s = scene(
        settings(Layout::Classic, true),
        Status::Ok,
        long_song(&CHINESE),
    );
    let size = (900, 300);
    walk(&bench, &mut s, size, (17.0, 18.5), |_, _, _| {});
    let next = scene(
        settings(Layout::Classic, true),
        Status::Ok,
        long_song(&JAPANESE),
    );
    s.set_lyrics(next.lyrics.clone());
    let mut path = Vec::new();
    walk(&bench, &mut s, size, (18.5, 20.0), |_, p, _| {
        let find = |words: &str| {
            let t = p.texts.iter().find(|t| t.text == words);
            t.map(|t| (t.at.1, t.paint.opacity))
        };
        path.push((find(CHINESE[0]), find(JAPANESE[0])));
    });
    let (old, new) = path[0];
    // 第一張還是原本的樣子，不是突然不見
    assert!(
        old.unwrap().1 > 0.9 && new.is_none_or(|n| n.1 < 0.1),
        "{old:?} {new:?}"
    );
    let new: Vec<_> = path.iter().filter_map(|p| p.1).collect();
    assert!(
        new[0].0 > new.last().unwrap().0 + 10.0,
        "要從下面進來，不是只有淡入"
    );
    assert!(path.last().unwrap().0.is_none() && new.last().unwrap().1 > 0.9);
}

#[test]
fn better_details_do_not_replay_the_entrance() {
    let bench = Bench::new();
    let mut s = scene(
        settings(Layout::Classic, true),
        Status::Ok,
        long_song(&CHINESE),
    );
    let size = (900, 300);
    walk(&bench, &mut s, size, (17.0, 18.5), |_, _, _| {});
    // 進場和離開的第一張看不出差別，要往後看一段
    let path = |s: &mut Scene, (from, to): (f64, f64)| {
        let mut seen = Vec::new();
        walk(&bench, s, size, (from, to), |_, p, _| {
            let all = p.texts.iter();
            seen.push(
                all.map(|t| (t.text.clone(), t.at, t.paint.opacity))
                    .collect::<Vec<_>>(),
            );
        });
        seen
    };
    let still = path(&mut s, (18.5, 18.6)).pop().unwrap();
    // 查完後才知道有幾份、從哪裡來，歌詞本身一樣
    let mut next = s.lyrics.clone();
    (next.count, next.source) = (next.count + 4, Some("AMLL"));
    s.set_lyrics(next.clone());
    for now in path(&mut s, (18.6, 18.9)) {
        assert_eq!(now, still);
    }
    assert_eq!(s.lyrics, next);
    // 字不一樣就要換
    next.lines[0].text.push('啊');
    s.set_lyrics(next);
    assert_ne!(path(&mut s, (18.9, 19.1)).pop().unwrap(), still);
}

#[test]
fn the_background_stays_until_the_next_cover_arrives() {
    let bench = Bench::new();
    let s = Settings {
        fullscreen: true,
        ..settings(Layout::Classic, true)
    };
    let mut s = scene(s, Status::Ok, long_song(&CHINESE));
    let mine = Some(("示範曲".to_string(), "Demo".to_string()));
    s.cover = mine.clone();
    let size = (1920, 1080);
    walk(&bench, &mut s, size, (16.0, 18.0), |_, _, _| {});
    let full = |_: &Scene, p: &Picture, t: f64| {
        assert_eq!(p.backdrop, 1.0, "{t}");
        assert_eq!(p.art.unwrap().opacity, 1.0, "{t}");
    };
    // 換歌後半秒封面才到
    s.cover = Some(("上一首".into(), "Demo".into()));
    walk(&bench, &mut s, size, (18.0, 18.5), full);
    s.cover = mine;
    walk(&bench, &mut s, size, (18.5, 19.0), full);
    // 一直等不到就收掉
    s.cover = Some(("上一首".into(), "Demo".into()));
    walk(&bench, &mut s, size, (19.0, 22.0), |_, _, _| {});
    let last = s.picture(&bench.painter.text, size, 1.0, false, START + 22.0);
    assert_eq!(last.backdrop, 0.0);
}

#[test]
fn the_background_moves_with_its_frame() {
    let bench = &mut Bench::new();
    let photo = back((256, 256), |x, y| [x as u8, y as u8, 90]);
    save("art-gradient", (256, 256), &photo);
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/target/preview/art-gradient.png"
    );
    bench.painter.set_art(&std::fs::read(file).unwrap());
    let size = (800, 300);
    let dark = back(size, |_, _| [0; 3]);
    let mut middle = |x: f32, y: f32, radius: f32| {
        let picture = Picture {
            size,
            scale: 1.0,
            opacity: 1.0,
            panel: 1.0,
            backdrop: 1.0,
            frame: Some((Rect::new(x, y, 200.0, 100.0), radius)),
            ..Default::default()
        };
        let out = bench.render(&dark, &picture);
        // 框的外面什麼都不能有
        for (i, p) in out.chunks_exact(4).enumerate() {
            let (px, py) = ((i as u32 % size.0) as f32, (i as u32 / size.0) as f32);
            let inside = (x..x + 200.0).contains(&px) && (y..y + 100.0).contains(&py);
            assert!(inside || p[..3] == [0; 3], "{radius}：({px}, {py}) {p:?}");
        }
        [(20.0, 50.0), (100.0, 50.0), (180.0, 50.0)].map(|(dx, dy)| {
            let i = ((y + dy) as usize * size.0 as usize + (x + dx) as usize) * 4;
            [out[i], out[i + 1], out[i + 2]]
        })
    };
    // 換樣子時畫在整個螢幕上，框在哪裡背景都要一樣
    // 戰術介面是直角，另一種是圓角
    for radius in [0.0, 18.0] {
        let (a, b) = (middle(0.0, 0.0, radius), middle(560.0, 180.0, radius));
        for (p, q) in a.iter().flatten().zip(b.iter().flatten()) {
            assert!(p.abs_diff(*q) <= 2, "{a:?} {b:?}");
        }
        assert!(a[0] != a[2]);
    }
}

#[test]
fn changing_the_size_grows_from_the_old_size() {
    let bench = Bench::new();
    let mut s = scene(
        settings(Layout::Classic, true),
        Status::Ok,
        long_song(&CHINESE),
    );
    let seen = |s: &mut Scene, t: f64| {
        let p = s.picture(&bench.painter.text, (900, 400), 1.0, false, START + t);
        let t = p.texts.iter().find(|t| t.text == CHINESE[0]).unwrap();
        (t.style.size * t.paint.scale, t.paint.opacity)
    };
    seen(&mut s, 17.5);
    let before = seen(&mut s, 18.5);
    s.settings.font_size += 8;
    let first = seen(&mut s, 18.5);
    assert!((first.0 - before.0).abs() < 1.0, "{before:?} {first:?}");
    assert!(first.1 > 0.9, "字不能先消失");
    let middle = seen(&mut s, 18.6);
    let after = seen(&mut s, 19.5);
    assert!(middle.0 > first.0 && middle.0 < after.0 && after.0 > before.0 + 4.0);
}

#[test]
fn previews_of_the_tactical_look() {
    previews_of_a_look(false, "tactical");
}

#[test]
fn previews_of_the_soft_look() {
    previews_of_a_look(true, "soft");
}

fn previews_of_a_look(soft: bool, prefix: &str) {
    let bench = &mut Bench::new();
    let cover = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png")).unwrap();
    let sunset = cover_file("art-sunset", sunset_cover);
    bench.painter.set_art(if soft { &sunset } else { &cover });
    for (name, layout, full, side, css, t) in [
        ("full-start", Layout::Classic, true, true, (1920, 1080), 9.0),
        (
            "full-middle",
            Layout::Classic,
            true,
            true,
            (1920, 1080),
            25.0,
        ),
        ("full-end", Layout::Classic, true, true, (1920, 1080), 47.0),
        (
            "full-mincho",
            Layout::Mincho,
            true,
            true,
            (1920, 1080),
            47.0,
        ),
        ("window", Layout::Classic, false, false, (900, 300), 46.0),
        (
            "window-cover",
            Layout::Classic,
            false,
            true,
            (1100, 500),
            25.0,
        ),
        (
            "window-square",
            Layout::Classic,
            false,
            false,
            (420, 420),
            25.0,
        ),
        (
            "window-low",
            Layout::Classic,
            false,
            false,
            (700, 200),
            25.0,
        ),
        (
            "window-line",
            Layout::Classic,
            false,
            false,
            (600, 90),
            25.0,
        ),
        (
            "window-mincho",
            Layout::Mincho,
            false,
            false,
            (340, 700),
            46.0,
        ),
        (
            "window-tiny",
            Layout::Classic,
            false,
            false,
            (420, 140),
            46.0,
        ),
    ] {
        let s = Settings {
            tactical: true,
            soft,
            fullscreen: full,
            side_cover: side,
            window_cover: side,
            ..settings(layout, css.0 == 340)
        };
        let words = if layout == Layout::Mincho {
            JAPANESE
        } else {
            CHINESE
        };
        let mut s = scene(s, Status::Ok, long_song(&words));
        s.cover = Some(("示範曲".into(), "Demo".into()));
        // 示範曲太長，把時間縮短成這首歌的長度
        let snapshot = Snapshot {
            title: "示範曲".into(),
            artist: "Demo".into(),
            duration: 50.0,
            updated_at: START * 1000.0,
            playing: true,
            ..Default::default()
        };
        s.tracker.update(Some(&snapshot), START * 1000.0);
        for i in 0..60 {
            let now = START + t - 8.0 + i as f64 * 0.1;
            s.picture(&bench.painter.text, css, 1.0, false, now);
        }
        shot(bench, &mut s, &format!("{prefix}-{name}"), css, 1.0, t);
    }
}

/// 夜晚的背景：深藍灰到靛藍的漸層，加上幾盞模糊的燈。lights 是 [橫, 直, 半徑, 亮度]，都以高度為 1。
/// 解鎖時歌詞後面有深色的底，背景要亮一點（lift）才透得出來
fn night(size: (u32, u32), lift: f32, lights: &[[f32; 4]]) -> Vec<u8> {
    let height = size.1 as f32;
    back(size, |x, y| {
        let (x, y) = (x / height, y / height);
        // 斜斜的幾道明暗，玻璃才折射得出東西
        let haze = (x * 2.3 + y * 1.7).sin() * 0.5 + 0.5;
        let mut color = [22.0 + 16.0 * y, 29.0 + 17.0 * y, 48.0 + 30.0 * y];
        for (c, add) in color.iter_mut().zip([22.0, 25.0, 36.0]) {
            *c = (*c + haze * add) * lift;
        }
        for [cx, cy, radius, strength] in lights {
            let far = (x - cx).hypot(y - cy) / radius;
            let disc = 1.0 - ((far - 0.45) / 0.75).clamp(0.0, 1.0);
            let glow = (-far * far * 0.4).exp() * 0.4;
            let light = (disc * disc * (3.0 - 2.0 * disc) * 0.5 + glow) * strength;
            for (c, warm) in color.iter_mut().zip([255.0, 190.0, 104.0]) {
                *c += (warm - *c) * light;
            }
        }
        // 一點雜訊，漸層才不會有一圈一圈的色階
        let noise = ((x * 9127.1 + y * 3571.7).sin() * 43758.547).fract().abs() - 0.5;
        color.map(|c| (c + noise + 0.5) as u8)
    })
}

/// 傍晚的桌布：淡藍到粉橘的天空，下面是幾層山
fn dusk(size: (u32, u32)) -> Vec<u8> {
    let (w, h) = (size.0 as f32, size.1 as f32);
    back(size, |x, y| {
        let (x, y) = (x / w, y / h);
        let mix = |a: [f32; 3], b: [f32; 3], k: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k);
        let mut color = mix([96.0, 128.0, 168.0], [226.0, 178.0, 156.0], y.min(1.0));
        for (base, tall, turn, hill) in [
            (0.52, 0.08, 5.0, [128.0, 126.0, 152.0]),
            (0.66, 0.07, 8.0, [84.0, 92.0, 122.0]),
            (0.82, 0.06, 11.0, [46.0, 56.0, 80.0]),
        ] {
            let top = base + (x * turn + base * 9.0).sin() * tall;
            color = mix(color, hill, ((y - top) * h).clamp(0.0, 1.0));
        }
        color.map(|c| c as u8)
    })
}

/// 把畫出來的示範封面存成圖檔再讀回來
fn cover_file(name: &str, paint: impl Fn(f32, f32) -> [u8; 3]) -> Vec<u8> {
    save(name, (600, 600), &back((600, 600), paint));
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/target/preview");
    std::fs::read(format!("{folder}/{name}.png")).unwrap()
}

/// 封面：海上的夕陽
fn sunset_cover(x: f32, y: f32) -> [u8; 3] {
    let k = y / 600.0;
    let mut color = [122.0 + 170.0 * k, 78.0 + 92.0 * k, 138.0 - 20.0 * k];
    let sun = (92.0 - (x - 300.0).hypot(y - 330.0)).clamp(0.0, 1.0);
    for (c, s) in color.iter_mut().zip([255.0, 214.0, 182.0]) {
        *c += (s - *c) * sun;
    }
    if y > 390.0 {
        let wave = ((y - 390.0) / 14.0 + (x / 70.0).sin() * 0.6).sin() * 0.5 + 0.5;
        color = [96.0 + 50.0 * wave, 52.0 + 30.0 * wave, 98.0 + 16.0 * wave];
    }
    color.map(|c| c as u8)
}

#[test]
fn soft_glass_takes_the_color_of_the_cover() {
    let bench = &mut Bench::new();
    let css = (1100, 500);
    let covers = [
        ("night", cover_file("art-night", night_cover)),
        ("sunset", cover_file("art-sunset", sunset_cover)),
        ("white", cover_file("art-white", |_, _| [250; 3])),
    ];
    let mut seen = Vec::new();
    for (name, art) in &covers {
        bench.painter.set_art(art);
        let s = Settings {
            soft: true,
            window_cover: true,
            ..settings(Layout::Classic, false)
        };
        let mut s = scene(s, Status::Ok, long_song(&CHINESE));
        s.cover = Some(("示範曲".into(), "Demo".into()));
        let photo = dusk(css);
        bench.look(&photo, css);
        let mut last = Picture::default();
        for i in 0..80 {
            let now = START + 20.0 + i as f64 / 16.0;
            last = s.picture(&bench.painter.text, css, 1.0, true, now);
        }
        let pixels = bench.render(&photo, &last);
        save(&format!("soft-cover-{name}"), css, &pixels);
        // 右邊沒有字的地方
        let mut sum = [0.0f32; 3];
        for y in 100..400 {
            for x in 850..1050 {
                let at = (y * css.0 as usize + x) * 4;
                (0..3).for_each(|i| sum[i] += pixels[at + 2 - i] as f32 / 60000.0);
            }
        }
        seen.push(sum);
    }
    let [night, sunset, white] = seen[..] else {
        unreachable!()
    };
    assert!(night[2] > night[0] + 6.0, "{night:?}");
    assert!(sunset[0] > sunset[2] + 6.0, "{sunset:?}");
    // 白色的封面配上亮的桌面，白字還是要看得清楚
    let back = render::painter::luminance(white.map(|c| c / 255.0));
    assert!(1.05 / (back + 0.05) > 4.5, "{white:?}");
}

/// 封面：夜裡的山坡和一盞燈
fn night_cover(x: f32, y: f32) -> [u8; 3] {
    let far = (x - 400.0).hypot(y - 215.0);
    let lamp = (62.0 - far).clamp(0.0, 1.0);
    let glow = (-(far / 130.0).powi(2)).exp() * 0.4;
    let mut color = [30.0 + y * 0.05, 40.0 + y * 0.07, 84.0 + y * 0.14];
    for (c, warm) in color.iter_mut().zip([240.0, 194.0, 126.0]) {
        *c += (warm - *c) * lamp.max(glow);
    }
    for (base, tall, wide, phase, hill) in [
        (390.0, 38.0, 95.0, 0.4, [50.0, 61.0, 118.0]),
        (460.0, 30.0, 130.0, 2.6, [36.0, 45.0, 92.0]),
        (530.0, 22.0, 80.0, 4.4, [23.0, 30.0, 64.0]),
    ] {
        let inside = (y - base - (x / wide + phase).sin() * tall).clamp(0.0, 1.0);
        for (c, h) in color.iter_mut().zip(hill) {
            *c += (h - *c) * inside;
        }
    }
    color.map(|c| c as u8)
}

/// 說明頁（images）用的圖，存在 target/showcase
#[test]
fn showcase() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/target/showcase");
    std::fs::create_dir_all(folder).unwrap();
    let bench = &mut Bench::new();
    save(
        "../showcase/art",
        (600, 600),
        &back((600, 600), night_cover),
    );
    let art = std::fs::read(format!("{folder}/art.png")).unwrap();
    bench.painter.set_art(&art);

    let glass = |layout, locked, size| Settings {
        material: "glass".into(),
        font_size: size,
        ..settings(layout, locked)
    };
    let kai = Settings {
        font: "kai".into(),
        ..glass(Layout::Classic, false, 30)
    };
    let tate = glass(Layout::Mincho, true, 44);
    let full = Settings {
        fullscreen: true,
        side_cover: true,
        ..settings(Layout::Classic, true)
    };
    let island = island(|s| s.roman = true);
    // 戰術玻璃
    let soft = |s: Settings| Settings { soft: true, ..s };
    let window = Settings {
        window_cover: true,
        ..settings(Layout::Classic, false)
    };
    let clear = Settings {
        island_style: "clear".into(),
        ..island.clone()
    };
    let wide: &[[f32; 4]] = &[
        [0.35, 0.3, 0.2, 0.95],
        [0.75, 0.75, 0.13, 0.75],
        [2.25, 0.2, 0.14, 0.8],
        [2.65, 0.6, 0.24, 1.0],
    ];
    let tall: &[[f32; 4]] = &[
        [0.12, 0.2, 0.09, 0.5],
        [0.44, 0.5, 0.12, 0.6],
        [0.2, 0.74, 0.14, 0.55],
        [0.6, 0.9, 0.07, 0.4],
    ];
    let desk: &[[f32; 4]] = &[
        [0.3, 0.32, 0.12, 0.55],
        [0.52, 0.5, 0.07, 0.4],
        [2.05, 0.18, 0.08, 0.4],
        [2.3, 0.42, 0.14, 0.6],
    ];
    // [名稱, 設定, 歌詞, 大小, 縮放, 秒, 滑鼠, 燈, 只留上面幾列]
    for (name, s, lines, css, scale, t, mouse, lights, rows) in [
        (
            "industrial-horizontal",
            kai,
            demo::lines(),
            (900, 300),
            1.25,
            4.2,
            None,
            wide,
            375,
        ),
        (
            "industrial-vertical",
            tate,
            japanese(),
            (340, 500),
            1.25,
            10.5,
            None,
            tall,
            625,
        ),
        (
            "industrial-island-rest",
            island.clone(),
            noted(),
            CANVAS,
            1.25,
            7.5,
            None,
            desk,
            230,
        ),
        (
            "industrial-island-open",
            island,
            noted(),
            CANVAS,
            1.25,
            7.5,
            Some((390.0, 20.0)),
            desk,
            230,
        ),
        (
            "industrial-fullscreen",
            full.clone(),
            long_song(&CHINESE),
            (1920, 1080),
            1.0 / 1.2,
            18.5,
            Some((900.0, 500.0)),
            desk,
            900,
        ),
        (
            "industrial-tate",
            Settings {
                layout: Layout::Mincho,
                ..full.clone()
            },
            long_song(&JAPANESE),
            (1920, 1080),
            1.0 / 1.2,
            18.5,
            None,
            desk,
            900,
        ),
        (
            "soft-glass-fullscreen",
            soft(full),
            long_song(&CHINESE),
            (1920, 1080),
            1.0 / 1.2,
            18.5,
            None,
            desk,
            900,
        ),
        (
            "soft-glass-window",
            soft(window),
            long_song(&CHINESE),
            (900, 400),
            1.25,
            18.5,
            None,
            wide,
            500,
        ),
        (
            "soft-glass-island",
            soft(clear),
            noted(),
            CANVAS,
            1.25,
            7.5,
            Some((390.0, 20.0)),
            desk,
            290,
        ),
    ] {
        let size = [css.0, css.1]
            .map(|v| (v as f32 * scale).round() as u32)
            .into();
        let photo = night(size, if s.locked || s.island { 1.0 } else { 1.9 }, lights);
        let mut s = scene(s, Status::Ok, lines);
        let glass = s.settings.material == "glass" || s.behind_glass();
        if glass {
            bench.look(&photo, size);
        }
        s.cover = Some(("示範曲".into(), "Demo".into()));
        // 一步一步走到 t 秒，換句的動畫才會到位
        let mut picture = Picture::default();
        for i in (0..=150).rev() {
            let now = START + t - i as f64 * 0.02;
            if mouse.is_some() {
                s.point(mouse, now);
            }
            picture = s.picture(&bench.painter.text, size, scale, glass, now);
        }
        let out = bench.render(&photo, &picture);
        let shown = (size.0, rows);
        save(
            &format!("../showcase/{name}"),
            shown,
            &out[..(shown.0 * rows * 4) as usize],
        );
    }
}

#[test]
fn buttons_act_only_when_released_on_the_same_button() {
    let bench = Bench::new();
    let mut set = settings(Layout::Classic, false);
    set.tools.push("lead".into());
    let mut s = scene(set, Status::Ok, demo::lines());
    s.picture(&bench.painter.text, (900, 300), 1.0, false, START);
    let middle = |tool: Tool| {
        let r = s.toolbar.buttons.iter().find(|b| b.0 == tool).unwrap().1;
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    };
    let (lock, next, later) = (middle(Tool::Lock), middle(Tool::Next), middle(Tool::Later));
    assert_eq!(s.press(lock, 0.0), None);
    assert_eq!(s.release(Some(next)), None); // 滑開就是反悔
    s.press(lock, 0.0);
    assert_eq!(s.release(Some(lock)), Some("lock"));
    // 時間按下就生效，按住會連續調整，放開就停
    assert_eq!(s.press(later, 0.0), Some("later"));
    assert_eq!(s.repeat(0.3), None);
    assert_eq!(s.repeat(0.43), Some("later"));
    assert_eq!(s.release(Some(later)), None);
    assert_eq!(s.repeat(9.0), None);
}

/// 三種畫面都用同一套：按「字級」換成滑桿，拖的時候馬上變，點其他地方就換回按鈕
#[test]
fn the_text_size_button_turns_into_a_slider() {
    let bench = &mut Bench::new();
    let base = settings(Layout::Classic, false);
    let tate = settings(Layout::Mincho, false);
    let modes = [
        ("window", (900, 300), base.clone()),
        ("vertical", (340, 760), tate.clone()),
        ("small", (210, 200), base.clone()),
        ("narrow", (110, 420), tate),
        (
            "full",
            (1920, 1080),
            Settings {
                fullscreen: true,
                ..base.clone()
            },
        ),
        (
            "island",
            (900, 260),
            Settings {
                island: true,
                ..base
            },
        ),
    ];
    for (look, soft, tactical) in [
        ("tactical", false, true),
        ("soft", true, true),
        ("glass", false, false),
    ] {
        for (name, size, set) in &modes {
            let set = Settings {
                soft,
                tactical,
                ..set.clone()
            };
            let island = set.island;
            let mut s = scene(set, Status::Ok, demo::lines());
            let mut now = START;
            let mut wait = |bench: &Bench, s: &mut Scene, at: (f32, f32)| {
                for _ in 0..40 {
                    now += 0.05;
                    s.point(Some(at), now);
                    s.picture(&bench.painter.text, *size, 1.0, false, now);
                }
                now
            };
            let over = (size.0 as f32 / 2.0, if island { 20.0 } else { 100.0 });
            wait(bench, &mut s, over);
            let find = |s: &Scene| {
                let button = s.toolbar.buttons.iter().find(|b| b.0 == Tool::Size);
                button.map(|b| (b.1.x + b.1.w / 2.0, b.1.y + b.1.h / 2.0))
            };
            let button = find(&s).unwrap_or_else(|| panic!("{look} {name} 沒有字級按鈕"));
            let t = wait(bench, &mut s, button);
            s.press(button, t);
            assert_eq!(s.release(Some(button)), None);
            wait(bench, &mut s, button);
            let line = s.toolbar.slider.expect(name);
            assert!(s.sizing() && s.toolbar.buttons.iter().all(|b| b.0 != Tool::Lock));
            // 拖到兩端就是最小和最大，超出視窗也一樣
            let y = line.y + line.h / 2.0;
            let t = wait(bench, &mut s, (line.x + line.w / 2.0, y));
            s.press((line.x + line.w / 2.0, y), t);
            assert!(s.sliding());
            let (least, most, _) = s.settings.sizes();
            for (x, want) in [(-500.0, least), (9999.0, most)] {
                let size = s.size_at(x).unwrap();
                assert_eq!(size, want, "{name}");
                s.settings.set_size(size);
            }
            s.settings.set_size(s.settings.sizes().2);
            assert_eq!(s.release(Some((-500.0, y))), None);
            let t = wait(bench, &mut s, (line.x + line.w * 0.4, y));
            let picture = s.picture(&bench.painter.text, *size, 1.0, false, t);
            let photo = back(*size, |_, _| [30, 36, 58]);
            save(
                &format!("slider-{look}-{name}"),
                *size,
                &bench.render(&photo, &picture),
            );
            // 點其他地方
            s.press((line.x + line.w / 2.0, 0.5), t);
            s.release(None);
            assert!(!s.sizing(), "{name}");
            // 滑鼠離開一陣子也會收起來
            wait(bench, &mut s, over);
            let button = find(&s).unwrap();
            s.press(button, t + 100.0);
            s.release(Some(button));
            assert!(s.sizing());
            s.point(None, t + 101.0);
            assert!(s.sizing());
            s.point(None, t + 105.0);
            assert!(!s.sizing());
        }
    }
}

/// 鎖定時停一下才出現解鎖按鈕，只有它點得到
#[test]
fn resting_on_locked_lyrics_offers_an_unlock_button() {
    let bench = &mut Bench::new();
    let base = Settings {
        locked: true,
        ..settings(Layout::Classic, false)
    };
    let modes = [
        ("window", (900, 300), base.clone()),
        ("low", (300, 50), base.clone()),
        (
            "narrow",
            (96, 400),
            Settings {
                layout: Layout::Mincho,
                ..base.clone()
            },
        ),
        (
            "island",
            (780, 300),
            Settings {
                island: true,
                ..base
            },
        ),
    ];
    for (look, soft, tactical) in [
        ("tactical", false, true),
        ("soft", true, true),
        ("glass", false, false),
    ] {
        for (name, size, set) in &modes {
            let set = Settings {
                soft,
                tactical,
                ..set.clone()
            };
            let mut s = scene(set, Status::Ok, demo::lines());
            let mut now = START;
            let mut wait = |bench: &Bench, s: &mut Scene, at: Option<(f32, f32)>, long: f64| {
                let end = now + long;
                while now < end {
                    now += 0.05;
                    s.point(at, now);
                    s.picture(&bench.painter.text, *size, 1.0, false, now);
                }
                now
            };
            let middle = (size.0 as f32 / 2.0, if name == &"low" { 4.0 } else { 16.0 });
            wait(bench, &mut s, None, 1.0);
            // 經過、或一直在動，都不會出現
            wait(bench, &mut s, Some(middle), 0.5);
            assert!(!s.unlock.visible(), "{name}");
            for i in 0..30 {
                wait(
                    bench,
                    &mut s,
                    Some((middle.0 + (i % 2) as f32 * 9.0, middle.1)),
                    0.1,
                );
            }
            assert!(!s.unlock.visible(), "{name}");
            let t = wait(bench, &mut s, Some(middle), 1.2);
            let rect = s.unlock.target().unwrap_or_else(|| panic!("{look} {name}"));
            assert!(rect.x >= 0.0 && rect.x + rect.w <= size.0 as f32);
            assert!(rect.y >= 0.0 && rect.y + rect.h <= size.1 as f32);
            // 按鈕以外的地方還是穿透
            assert!(!s.on_unlock() && !s.on_island());
            assert_eq!(s.press(middle, t), None);
            assert_eq!(s.release(Some(middle)), None);
            let picture = s.picture(&bench.painter.text, *size, 1.0, false, t);
            let photo = back(*size, |_, _| [30, 36, 58]);
            save(
                &format!("unlock-{look}-{name}"),
                *size,
                &bench.render(&photo, &picture),
            );
            let key = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            // 停在上面就不會收起來
            let t = wait(bench, &mut s, Some(key), 5.0);
            assert!(s.on_unlock(), "{look} {name}");
            assert_eq!(s.press(key, t), None);
            assert_eq!(s.release(Some(key)), Some("lock"));
            // 沒去按就收起來，離開再回來才會再出現
            wait(bench, &mut s, Some(middle), 4.0);
            assert!(!s.unlock.visible() && !s.on_unlock(), "{name}");
            wait(bench, &mut s, None, 1.0);
            wait(bench, &mut s, Some(middle), 1.5);
            assert!(s.unlock.visible(), "{name}");
            // 解鎖後就不見了
            s.settings.locked = false;
            wait(bench, &mut s, Some(middle), 0.2);
            assert!(!s.unlock.visible());
        }
    }
}

#[test]
fn an_unlock_button_under_the_mouse_cannot_be_clicked_by_accident() {
    let bench = &Bench::new();
    let set = Settings {
        locked: true,
        ..settings(Layout::Classic, false)
    };
    let mut s = scene(set, Status::Ok, demo::lines());
    let look = |s: &mut Scene, at: (f32, f32), from: f64| {
        for i in 0..30 {
            let now = START + from + i as f64 * 0.05;
            s.point(Some(at), now);
            s.picture(&bench.painter.text, (900, 300), 1.0, false, now);
        }
    };
    let under = (850.0, 276.0);
    look(&mut s, under, 0.0);
    assert!(s.unlock.visible() && !s.on_unlock());
    // 移開再回來才算
    look(&mut s, (450.0, 200.0), 1.5);
    look(&mut s, under, 3.0);
    assert!(s.on_unlock());
}

/// 會真的在螢幕左上角開一個小視窗幾秒鐘，所以平常不跑：
/// cargo test --lib real_window -- --ignored --nocapture
#[test]
#[ignore]
fn real_window() {
    use super::{Event, Screen};
    use crate::{
        settings::Bounds,
        window::{Handlers, Hits, Window},
    };
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    use windows::Win32::{
        Foundation::{FILETIME, POINT},
        System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
        UI::{
            HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, SetWindowPos, WindowFromPoint, HWND_TOP,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WINDOW_EX_STYLE, WS_POPUP, WS_VISIBLE,
            },
        },
    };

    let _bench = Bench::new(); // 初始化 COM
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let (moves, moved) = mpsc::channel();
    let window = Window::create(move || Handlers {
        mouse: Box::new(|_| {}),
        command: Box::new(|_| {}),
        settled: Box::new(|_| {}),
        moved: Box::new(move |b| {
            let _ = moves.send(b);
        }),
        hidden: Box::new(|| {}),
    })
    .unwrap();
    let place = Bounds {
        x: 60,
        y: 60,
        width: 700,
        height: 240,
    };
    window.place(Layout::Classic, Some(place)).unwrap();
    assert!(moved.try_recv().is_err(), "還沒顯示時的定位不該被記下來");

    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
    let (sender, events) = mpsc::channel();
    let mut screen = Screen::new(window.clone(), fonts, sender);
    let cpu = || {
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d).unwrap() };
        (t[2].dwLowDateTime as f64 + t[3].dwLowDateTime as f64) / 1e7
    };
    let mut start = START;
    for (material, tactical) in [("plain", false), ("plain", true), ("glass", true)] {
        let s = Settings {
            material: material.into(),
            tactical,
            ..settings(Layout::Classic, true)
        };
        let mut scene = scene(s, Status::Ok, demo::lines());
        let mut run = |screen: &mut Screen, seconds: f64| {
            let (clock, from) = (Instant::now(), start);
            while clock.elapsed().as_secs_f64() < seconds {
                let now = from + clock.elapsed().as_secs_f64();
                screen.draw(&mut scene, window.scale(), now);
                assert!(screen.last.is_some(), "沒有畫出來");
                let wait = Duration::from_secs_f64(scene.next_step(now));
                while let Ok(Event::Look) = events.recv_timeout(wait) {
                    if events.try_recv().is_err() {
                        break;
                    }
                }
            }
            start = from + seconds;
        };
        run(&mut screen, 0.5);
        window.show();
        let (before, clock) = (cpu(), Instant::now());
        run(&mut screen, 4.0);
        let cores = std::thread::available_parallelism().unwrap().get() as f64;
        let share = (cpu() - before) / clock.elapsed().as_secs_f64() / cores * 100.0;
        let mut memory = PROCESS_MEMORY_COUNTERS::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut memory, size).unwrap() };
        let megabytes = memory.WorkingSetSize as f64 / 1e6;
        println!("{material}，戰術介面 {tactical}: CPU {share:.2}%，記憶體 {megabytes:.0} MB");
        assert_eq!(screen.hidden, material == "glass");
        assert_eq!(screen.capture.is_some(), material == "glass");
        assert_eq!(window.set_hidden_from_capture(material == "glass"), true);
        start = START;
    }

    let front = || unsafe { WindowFromPoint(POINT { x: 200, y: 200 }) };
    assert_eq!(front(), window.hwnd());
    window.set_click_through(true);
    assert_ne!(front(), window.hwnd(), "鎖定時滑鼠要穿透");
    window.set_click_through(false);
    assert_eq!(front(), window.hwnd());

    // 沒有置頂時會被一般的視窗蓋住，叫出來後回到最前面，但仍然不置頂
    assert!(window.is_front());
    window.set_topmost(false);
    let other = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            windows_core::w!("STATIC"),
            windows_core::w!("測試用的視窗"),
            WS_POPUP | WS_VISIBLE,
            100,
            100,
            400,
            150,
            None,
            None,
            None,
            None,
        )
        .unwrap()
    };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe { SetWindowPos(other, Some(HWND_TOP), 0, 0, 0, 0, flags).unwrap() };
    assert!(!window.is_front(), "被蓋住了");
    window.raise();
    assert!(window.is_front() && !crate::window::topmost(window.hwnd()));
    unsafe { DestroyWindow(other).unwrap() };
    window.set_topmost(true);

    // 縮放後要用新的大小重畫
    window.set_hits(Hits::default());
    let next = Bounds {
        width: 500,
        height: 200,
        ..place
    };
    window.place(Layout::Classic, Some(next)).unwrap();
    assert_eq!(moved.try_iter().last(), Some(next));
    let mut scene = scene(settings(Layout::Classic, true), Status::Ok, demo::lines());
    screen.draw(&mut scene, window.scale(), START + 3.0);
    assert_eq!(screen.last.as_ref().unwrap().size, (500, 200));

    window.hide();
    screen.draw(&mut scene, window.scale(), START + 9.0);
    assert!(screen.capture.is_none(), "隱藏時不能繼續擷取");
    window.close();
}

/// 換樣子、換歌時底色不能閃。會真的把視窗、靈動島和全螢幕輪流顯示在主螢幕上，
/// 大約六秒，所以平常不跑：
/// cargo test --lib real_switch -- --ignored --nocapture
#[test]
#[ignore]
fn real_switch() {
    use super::Screen;
    use crate::{
        settings::Bounds,
        window::{Handlers, Window},
    };
    use std::{
        cell::RefCell,
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc,
        },
        time::{Duration, Instant},
    };
    use windows::Win32::{
        Foundation::{HWND, POINT},
        Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
            GetPixel, ReleaseDC, SelectObject, SRCCOPY,
        },
        UI::{
            HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, IsWindowVisible, PeekMessageW,
                WindowFromPoint, MSG, PM_REMOVE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_POPUP, WS_VISIBLE,
            },
        },
    };

    let _bench = Bench::new(); // 初始化 COM
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let window = Window::create(move || Handlers {
        mouse: Box::new(|_| {}),
        command: Box::new(|_| {}),
        moved: Box::new(|_| {}),
        settled: Box::new(|_| {}),
        hidden: Box::new(|| {}),
    })
    .unwrap();
    let start = Bounds {
        x: 60,
        y: 60,
        width: 700,
        height: 240,
    };
    window.place(Layout::Classic, Some(start)).unwrap();
    let monitor = window.here().unwrap();
    let (dock, area) = (monitor.dock(), monitor.full);
    // 每個位置都包含靈動島，才有一點從頭到尾都在底色裡面
    let around = |wide: u32, high: u32| Bounds {
        x: dock.x + (dock.width as i32 - wide as i32) / 2,
        y: dock.y,
        width: wide,
        height: high,
    };
    let (small, large) = (around(700, 240), around(1000, 320));
    window.place(Layout::Classic, Some(small)).unwrap();
    // 後面墊一塊淺色的，底色疊兩次或不見都看得出來
    let behind = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            windows_core::w!("STATIC"),
            None,
            WS_POPUP | WS_VISIBLE,
            area.x,
            area.y,
            area.width as i32,
            area.height as i32 / 2,
            None,
            None,
            None,
            None,
        )
        .unwrap()
    };
    let pump = || unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    };
    pump();

    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
    let (sender, _events) = mpsc::channel();
    let screen = RefCell::new(Screen::new(window.clone(), fonts, sender));
    // 沒有字，量到的才只有底色
    let first = settings(Layout::Classic, false);
    let scene = RefCell::new(scene(first, Status::Ok, Vec::new()));
    let clock = Instant::now();
    let now = || START + clock.elapsed().as_secs_f64();
    let run = |seconds: f64| {
        let end = now() + seconds;
        while now() < end {
            pump();
            let scale = window.scale();
            screen
                .borrow_mut()
                .draw(&mut scene.borrow_mut(), scale, now());
            std::thread::sleep(Duration::from_millis(4));
        }
    };
    run(0.05);
    window.show();
    window.raise();
    run(0.6);

    // 靈動島裡面、靠近上緣的一點，一直看它在螢幕上多亮
    let spot = POINT {
        x: dock.x + dock.width as i32 / 2,
        y: dock.y + (16.0 * monitor.scale) as i32,
    };
    // 只看一個點的話，標籤下面的細線剛好經過也會變亮，看起來像閃了一下。
    // 所以一次拿上下一小段，取中間值：整片底色變了才算
    let (spot_x, spot_y) = (spot.x, spot.y);
    let reach = (6.0 * monitor.scale) as i32;
    let light = move || unsafe {
        let high = reach * 2 + 1;
        let dc = GetDC(None);
        let copy = CreateCompatibleDC(Some(dc));
        let bitmap = CreateCompatibleBitmap(dc, 1, high);
        let old = SelectObject(copy, bitmap.into());
        let top = spot_y - reach;
        BitBlt(copy, 0, 0, 1, high, Some(dc), spot_x, top, SRCCOPY).unwrap();
        let mut seen: Vec<_> = (0..high)
            .map(|y| (GetPixel(copy, 0, y).0 & 255) as i32)
            .collect();
        SelectObject(copy, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(copy);
        ReleaseDC(None, dc);
        seen.sort_unstable();
        seen[seen.len() / 2]
    };
    // 做 act 的時候一直看，回傳之前、途中最暗和最亮、之後
    let watch = |act: &dyn Fn()| {
        let before = light();
        let done = Arc::new(AtomicBool::new(false));
        let watcher = {
            let done = done.clone();
            std::thread::spawn(move || {
                let mut seen = Vec::new();
                while !done.load(Ordering::Relaxed) {
                    seen.push(light());
                }
                seen
            })
        };
        std::thread::sleep(Duration::from_millis(50));
        act();
        done.store(true, Ordering::Relaxed);
        let seen = watcher.join().unwrap();
        let (dark, bright) = (*seen.iter().min().unwrap(), *seen.iter().max().unwrap());
        (before, dark, bright, light(), seen.len())
    };

    let veil = HWND(window.veil as _);
    let veiled = || unsafe { IsWindowVisible(veil) }.as_bool();
    // 途中畫在另一個視窗上，自己仍然算顯示中
    let leap = |change: &dyn Fn(&mut Settings), to: Bounds| {
        assert!(!veiled());
        let begin = now();
        {
            let (mut scene, mut screen) = (scene.borrow_mut(), screen.borrow_mut());
            change(&mut scene.settings);
            let line = scene.line();
            scene.leap();
            assert!(screen.leave(line, to, false, begin));
            scene.leaping = true;
            scene.arriving = Tween::at(0.0);
        }
        window.put(to).unwrap();
        assert!(veiled() && window.visible() && window.bounds() == Some(to));
        let mut frames = 0;
        while scene.borrow().leaping {
            run(0.0001);
            frames += 1;
            assert!(now() < begin + 2.0, "動畫沒有結束");
            // 途中滑鼠不能被蓋著的動畫擋住
            assert_ne!(unsafe { WindowFromPoint(spot) }, veil);
        }
        let slow = (now() - begin) * 1000.0 / frames as f64;
        println!("  每張 {slow:.1} ms");
        assert!(frames > 15, "只畫了 {frames} 張");
        assert!(!veiled() && screen.borrow().leap.is_none());
        let size = screen.borrow().last.as_ref().unwrap().size;
        assert_eq!(size, (to.width, to.height));
        run(0.45);
    };

    let mut results = Vec::new();
    let mut check = |name: &str, act: &dyn Fn()| {
        println!("{name}");
        let seen = watch(act);
        let (before, dark, bright, after, count) = seen;
        println!("  底色：{before} 變成 {after}，途中 {dark} 到 {bright}，看了 {count} 次");
        results.push((name.to_string(), seen));
    };
    let window_like = |s: &mut Settings| (s.island, s.fullscreen) = (false, false);
    check("視窗換大小", &|| leap(&window_like, large));
    check("視窗到靈動島", &|| leap(&|s| s.island = true, dock));
    check("靈動島到全螢幕", &|| {
        leap(&|s| (s.island, s.fullscreen) = (false, true), area)
    });
    check("全螢幕到視窗", &|| leap(&window_like, small));
    // 全螢幕有封面背景時換歌，新封面晚半秒才到
    save("art-switch", (64, 64), &back((64, 64), |_, _| [235; 3]));
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/target/preview/art-switch.png");
    let art = std::fs::read(file).unwrap();
    let cover = |title: &str| {
        screen.borrow_mut().set_art(art.clone());
        let mut scene = scene.borrow_mut();
        scene.turned = Tween::at(1.0);
        scene.cover = Some((title.into(), "Demo".into()));
    };
    cover("示範曲");
    run(0.05); // 換封面後要先畫過一張，才有畫面可以接
    let quiet = |s: &mut Settings| (s.fullscreen, s.side_cover) = (true, false);
    leap(&quiet, area);
    run(0.9);
    check("全螢幕換歌", &|| {
        let next = Snapshot {
            title: "下一首".into(),
            artist: "Demo".into(),
            duration: demo::DURATION,
            updated_at: now() * 1000.0,
            playing: true,
            ..Default::default()
        };
        let at = now() * 1000.0;
        scene.borrow_mut().tracker.update(Some(&next), at);
        run(0.5);
        cover("下一首");
        run(0.9);
    });

    unsafe { DestroyWindow(behind).unwrap() };
    window.close();
    let first = results[0].1 .0;
    assert!((45..100).contains(&first), "墊在後面的視窗沒有出現");
    for (name, (before, dark, bright, after, _)) in results {
        // 只能在前後兩種亮度之間變化
        let (low, high) = (before.min(after), before.max(after));
        assert!(
            low - dark < 12 && bright - high < 12,
            "{name}：底色閃了一下"
        );
    }
}

/// 放大到全螢幕和縮回來順不順。會真的把主螢幕占滿兩次，大約五秒，所以平常不跑：
/// cargo test --release --lib real_fullscreen -- --ignored --nocapture
#[test]
#[ignore]
fn real_fullscreen() {
    use super::Screen;
    use crate::window::{Handlers, Window};
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    use windows::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };

    let _bench = Bench::new(); // 初始化 COM
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let window = Window::create(move || Handlers {
        mouse: Box::new(|_| {}),
        command: Box::new(|_| {}),
        moved: Box::new(|_| {}),
        settled: Box::new(|_| {}),
        hidden: Box::new(|| {}),
    })
    .unwrap();
    window.place(Layout::Classic, None).unwrap();
    let small = window.bounds().unwrap();
    let area = window.here().unwrap().full;
    let fonts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
    let (sender, events) = mpsc::channel::<super::Event>();
    let mut screen = Screen::new(window.clone(), fonts, sender);
    let first = settings(Layout::Classic, false);
    let mut scene = scene(first, Status::Ok, long_song(&CHINESE));
    let art = concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png");
    let art = std::fs::read(art).unwrap();
    let clock = Instant::now();
    let now = || START + 16.5 + clock.elapsed().as_secs_f64();
    // 和程式的主迴圈一樣等待
    let turn = |screen: &mut Screen, scene: &mut Scene| {
        let stepped = Instant::now();
        screen.draw(scene, window.scale(), now());
        let drawn = stepped.elapsed();
        let _ = events.recv_timeout(Duration::from_secs_f64(scene.next_step(now())));
        std::thread::sleep(super::PAUSE.saturating_sub(stepped.elapsed()));
        drawn.as_secs_f64() * 1000.0
    };
    turn(&mut screen, &mut scene);
    screen.set_art(art);
    scene.cover = Some(("示範曲".into(), "Demo".into()));
    window.show();
    window.raise();
    let settle = now() + 0.8;
    while now() < settle {
        turn(&mut screen, &mut scene);
    }
    let mut worst = Vec::new();
    for (name, full, to) in [("放大", true, area), ("縮小", false, small)] {
        scene.settings.fullscreen = full;
        let begin = Instant::now();
        let line = scene.line();
        scene.leap();
        assert!(screen.leave(line, to, false, now()));
        scene.leaping = true;
        scene.arriving = Tween::at(0.0);
        window.put(to).unwrap();
        let left = begin.elapsed().as_secs_f64() * 1000.0;
        // 框變寬了多少，0 到 1；一次走太多就是抽幀
        let part = |screen: &Screen| {
            let last = screen.leap.as_ref()?.last.as_ref()?;
            let w = last.frame?.0.w * last.scale;
            let (a, b) = match full {
                true => (small.width as f32, to.width as f32),
                false => (area.width as f32, to.width as f32),
            };
            Some((w - a) / (b - a))
        };
        let (mut at, mut drawn, mut times, mut steps) = (0.0, Vec::new(), Vec::new(), Vec::new());
        let mut shown = Instant::now();
        while scene.leaping {
            drawn.push(turn(&mut screen, &mut scene));
            times.push(shown.elapsed().as_secs_f64() * 1000.0);
            shown = Instant::now();
            let next = part(&screen).unwrap_or(1.0);
            steps.push(next - at);
            at = next;
        }
        let end = now() + 0.6;
        while now() < end {
            turn(&mut screen, &mut scene);
        }
        println!("{name}：準備蓋上去 {left:.0} ms，共 {} 張", times.len());
        println!("  畫一張花 {drawn:.0?}");
        println!("  每張隔 {times:.0?}");
        println!("  每張走 {steps:.3?}");
        worst.push(steps.iter().fold(0.0f32, |a, b| a.max(*b)));
    }
    window.close();
    assert!(worst.iter().all(|w| *w < 0.15), "有一張跳太遠：{worst:?}");
}
