//! 離屏繪製。除了檢查結果，也把圖存到 target/glass-preview 供人看。

use super::*;
use crate::{
    fonts::{face, plain},
    painter::{Picture, Text},
    testing::{back, save, Bench},
    text::{Style, REACH},
};

const W: u32 = 700;
const H: u32 = 330;

fn render(bench: &mut Bench, back: &[u8], lines: &[(&str, Style, f32, f32, Paint)]) -> Vec<u8> {
    bench.look(back, (W, H));
    let texts = lines.iter().map(|(text, style, x, y, paint)| Text {
        text: text.to_string(),
        at: (
            x + (style.size * REACH).ceil(),
            y + (style.size * REACH).ceil(),
        ),
        style: style.clone(),
        paint: *paint,
    });
    let picture = Picture {
        size: (W, H),
        scale: 1.0,
        opacity: 1.0,
        texts: texts.collect(),
        ..Default::default()
    };
    bench.render(back, &picture)
}

fn style(size: f32) -> Style {
    Style {
        face: crate::fonts::Face {
            weight: 700,
            ..plain()
        },
        size,
        vertical: false,
        wrap: 640.0,
        spacing: 0.0,
        leading: 0.0,
        center: false,
        trim: false,
    }
}

fn paint(progress: f32) -> Paint {
    Paint {
        glass: true,
        progress,
        ..Default::default()
    }
}

#[test]
fn glass_bends_what_is_behind_it() {
    // 背景左右各半不同色：折射會讓字裡的分界跟外面的分界錯開；
    // 只是半透明的話，藍色不會跑到紅色那一側
    let mut bench = Bench::new();
    let red_blue = back(
        (W, H),
        |x, _| if x < 350.0 { [220, 0, 0] } else { [0, 0, 220] },
    );
    let bar = Style {
        wrap: 400.0,
        ..style(200.0)
    };
    let out = render(
        &mut bench,
        &red_blue,
        &[("一", bar, 200.0, 20.0, paint(0.0))],
    );
    let blue_on_red_side = (0..H as usize)
        .flat_map(|y| (330..349).map(move |x| (y * W as usize + x) * 4))
        .filter(|&i| out[i] > out[i + 2].saturating_add(40))
        .count();
    let vertical = Style {
        wrap: 400.0,
        ..style(200.0)
    };
    // 「一」的上下緣只會上下折射，「丨」的左右緣才會左右折射
    let out = render(
        &mut bench,
        &red_blue,
        &[("丨", vertical, 200.0, 20.0, paint(0.0))],
    );
    let sideways = (0..H as usize)
        .flat_map(|y| (200..500).map(move |x| (y * W as usize + x, x)))
        .filter(|&(i, x)| {
            let (b, r) = (out[i * 4], out[i * 4 + 2]);
            (x < 346 && b > r.saturating_add(40)) || (x > 354 && r > b.saturating_add(40))
        })
        .count();
    assert_eq!(blue_on_red_side, 0);
    assert!(sideways > 50, "折射到另一側的點只有 {sideways}");
}

#[test]
fn sung_part_takes_the_lyric_color() {
    // 唱到哪裡要一眼看得出來：綠色的歌詞，唱過的字是綠的，還沒唱的不是
    let mut bench = Bench::new();
    let gray = back((W, H), |_, _| [90, 90, 90]);
    let green = Paint {
        color: [0.1, 0.9, 0.3],
        ..paint(2.0)
    };
    let out = render(
        &mut bench,
        &gray,
        &[("一一一一", style(100.0), 20.0, 20.0, green)],
    );
    let greenish = |from: usize| {
        (0..H as usize)
            .flat_map(|y| (from..from + 80).map(move |x| (y * W as usize + x) * 4))
            .filter(|&i| out[i + 1] as i32 > out[i + 2] as i32 + 60)
            .count()
    };
    assert!(greenish(50) > 200, "唱過的字");
    assert_eq!(greenish(350), 0, "還沒唱的字");
}

#[test]
fn preview() {
    let mut bench = Bench::new();
    let photo = |x: f32, y: f32| {
        let v = |f: f32, p: f32| (((x * f + y * 0.021 + p).sin() * 0.5 + 0.5) * 110.0 + 70.0) as u8;
        [v(0.012, 0.0), v(0.017, 2.0), v(0.009, 4.0)]
    };
    // 像網頁或文件：密集的橫線最容易讓字看不清楚
    let page = |x: f32, y: f32| {
        let text = y % 22.0 < 9.0 && (x * 0.37).sin() + (x * 0.11 + y).sin() > -0.4;
        if text {
            [40, 44, 52]
        } else {
            [248, 248, 246]
        }
    };
    let stripes = |x: f32, _: f32| match (x % 140.0) as u32 {
        0..60 => [255, 255, 255],
        60..90 => [28, 28, 30],
        _ => [59, 130, 246],
    };
    let backs = [
        (
            "dark",
            back((W, H), |_, y| [22, 26, (36.0 + y * 0.08) as u8]),
        ),
        ("white", back((W, H), |_, _| [246, 246, 244])),
        ("photo", back((W, H), photo)),
        ("page", back((W, H), page)),
        ("stripes", back((W, H), stripes)),
    ];
    for (name, back) in backs {
        let kai = |size| Style {
            face: face("kai", false),
            ..style(size)
        };
        let upright = Style {
            face: face("mincho", true),
            vertical: true,
            wrap: 320.0,
            ..style(40.0)
        };
        let next = Paint {
            opacity: 0.6,
            ..paint(0.0)
        };
        let mint = Paint {
            color: [0.61, 0.96, 0.81],
            ..paint(9.0)
        };
        let out = render(
            &mut bench,
            &back,
            &[
                ("夜燈一盞一盞亮起", style(64.0), 0.0, 0.0, paint(4.4)),
                ("鍵盤的聲音慢慢變輕", style(40.0), 0.0, 95.0, next),
                ("Glass letters 流動", style(40.0), 0.0, 155.0, mint),
                ("使用者現在的大小與楷體", kai(33.0), 0.0, 220.0, paint(5.5)),
                ("小字也要看得清楚", style(22.0), 0.0, 275.0, paint(4.0)),
                ("窓の外に小さな", upright, 600.0, 0.0, paint(3.5)),
            ],
        );
        save(&format!("glass-{name}"), (W, H), &out);
    }
}

#[test]
fn a_still_background_is_not_reported_as_a_change() {
    // 自己重畫也會讓系統送來新畫面；分不出來的話會一直重畫
    let mut bench = Bench::new();
    let gray = back((W, H), |x, _| [x as u8, 90, 90]);
    assert!(bench.look(&gray, (W, H)));
    assert!(!bench.look(&gray, (W, H)));
    let moved = back((W, H), |x, _| [(x + 40.0) as u8, 90, 90]);
    assert!(bench.look(&moved, (W, H)));
}
