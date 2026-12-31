//! 設定視窗裡有哪些設定，以及改了之後怎麼套用。視窗本身在 render/panel.rs。

use crate::{
    autostart, hotkeys,
    overlay::{rgb, Report},
    render::{
        lang::{tr, LANGS},
        panel::{Choice, Control, Item, Panel, Row, Tab, View, LISTENED, LISTENING},
        say,
    },
    settings::{self, clamp_lead, Settings},
    App,
};
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager};

/// 同一個選項的中文、英文和日文
type Words = [&'static str; 3];

const COLORS: [&str; 5] = ["#ffffff", "#ffe08a", "#9cf5cf", "#a5d8ff", "#ffc2d9"];
const BACKDROPS: [(Words, &str); 4] = [
    (["全透明", "None", "なし"], "0"),
    (["淡", "Light", "薄い"], "0.35"),
    (["中", "Medium", "中間"], "0.6"),
    (["深", "Dark", "濃い"], "0.85"),
];
const KARAOKE: [(Words, &str); 3] = [
    (["開啟", "On", "オン"], "all"),
    (
        [
            "只在有精準時間時",
            "Only with exact timing",
            "正確な時刻があるときだけ",
        ],
        "exact",
    ),
    (["關閉", "Off", "オフ"], "off"),
];
const MATERIALS: [(Words, &str); 2] = [
    (["一般", "Plain", "標準"], "plain"),
    (["折射玻璃", "Refractive glass", "屈折ガラス"], "glass"),
];
/// 歌詞、視窗和選單一起換。液態玻璃的歌詞沒有裝飾
const STYLES: [(Words, &str); 3] = [
    (["戰術介面", "Tactical", "タクティカル"], "tactical"),
    (["戰術玻璃", "Tactical glass", "タクティカルグラス"], "soft"),
    (["液態玻璃", "Liquid glass", "リキッドガラス"], "glass"),
];
const LINES: [(Words, &str); 6] = [
    (["1 句", "1", "1 行"], "1"),
    (["2 句", "2", "2 行"], "2"),
    (["3 句", "3", "3 行"], "3"),
    (["5 句", "5", "5 行"], "5"),
    (["7 句", "7", "7 行"], "7"),
    (["不限制", "No limit", "制限なし"], "0"),
];
const MOTIONS: [(Words, &str); 2] = [
    (
        ["平滑捲動", "Scroll together", "まとめてスクロール"],
        "scroll",
    ),
    (["逐句跟上", "Line by line", "一行ずつ追従"], "follow"),
];
const OTHERS: [(Words, &str); 2] = [
    (["照常顯示", "Keep showing", "表示したまま"], "show"),
    (["自動隱藏", "Hide", "自動で隠す"], "hide"),
];
const DIRECTIONS: [(Words, &str); 3] = [
    (["自動", "Automatic", "自動"], "auto"),
    (["直式", "Vertical", "縦書き"], "vertical"),
    (["橫式", "Horizontal", "横書き"], "horizontal"),
];
const ISLAND_STYLES: [(Words, &str); 4] = [
    (["黑色", "Black", "黒"], "black"),
    (["半透明", "Translucent", "半透明"], "clear"),
    (["封面", "Cover", "ジャケット"], "cover"),
    (["沒有底色", "None", "なし"], "none"),
];
const ISLAND_SHAPES: [(Words, &str); 3] = [
    (["膠囊", "Pill", "カプセル"], "pill"),
    (["圓角", "Rounded", "角丸"], "round"),
    (["貼齊上緣", "Attached to top", "上端に密着"], "notch"),
];
/// 戰術介面沒有圓角，同樣三種選擇換成斜切和直角
const CUT_SHAPES: [(Words, &str); 3] = [
    (["斜切角", "Cut corners", "角カット"], "pill"),
    (["直角", "Square", "直角"], "round"),
    (["貼齊上緣", "Attached to top", "上端に密着"], "notch"),
];
const ISLAND_HIDES: [(Words, &str); 3] = [
    (["不隱藏", "Never", "隠さない"], "never"),
    (["沒有歌詞時", "When no lyrics", "歌詞がないとき"], "idle"),
    (["平常都隱藏", "Always", "普段は隠す"], "always"),
];
const COVERS: [(Words, &str); 4] = [
    (["都顯示", "Everywhere", "すべて"], "both"),
    (["只在全螢幕", "Full screen", "全画面だけ"], "full"),
    (["只在小視窗", "Window", "小画面だけ"], "window"),
    (["不顯示", "Never", "表示しない"], "none"),
];
/// 小視窗和靈動島上可以選的按鈕，存在設定的 tools
const TOOLS: [(Words, &str); 7] = [
    (["字級", "Text size", "文字サイズ"], "size"),
    (["換歌詞", "Change lyrics", "歌詞を変更"], "next"),
    (["設定", "Settings", "設定"], "settings"),
    (["靈動島", "Island", "アイランド"], "island"),
    (["全螢幕", "Full screen", "全画面"], "fullscreen"),
    (["歌詞時間", "Timing", "歌詞の時間"], "lead"),
    (["字體", "Font", "フォント"], "font"),
];
/// 顯示或隱藏按鈕的 id 開頭
pub const TOOL: &str = "tool:";
/// 語言的名稱用它自己的文字寫，選錯了也找得回來
const LANGUAGES: [(Words, &str); 4] = [
    (["跟隨系統", "System", "システム"], "auto"),
    ([LANGS[0].1; 3], LANGS[0].0),
    ([LANGS[1].1; 3], LANGS[1].0),
    ([LANGS[2].1; 3], LANGS[2].0),
];
/// 字型本身在 render/fonts.rs，工具列上的名稱在 overlay/scene.rs
pub const FONTS: [(Words, &str); 7] = [
    (["預設", "Default", "既定"], "auto"),
    (["戰術", "Tactical", "タクティカル"], "tactical"),
    (["黑體", "Sans", "ゴシック"], "gothic"),
    (["明朝", "Serif", "明朝"], "mincho"),
    (["圓體", "Rounded", "丸ゴシック"], "round"),
    (["楷體", "Kai", "楷書"], "kai"),
    (["手寫", "Handwritten", "手書き"], "hand"),
];

/// 設定視窗和自訂顏色的滑桿
#[derive(Default)]
pub struct Preferences {
    panel: Mutex<Option<Panel>>,
    /// 滑桿的色相、彩度、亮度。白色和黑色沒有色相，只看色碼的話滑桿會跳回 0
    pub hsl: Mutex<[f64; 3]>,
    /// 展開了「更多設定」的分頁，重新打開視窗時全部收起
    unfolded: Mutex<Vec<String>>,
}

/// 快捷鍵的設定，後面接動作的名稱
const HOTKEY: &str = "hotkey:";

/// 展開或收起「更多設定」的 id 開頭。沒有等號，才不會和設定混在一起
const FOLD: &str = "more:";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// 打開設定視窗；已經開著就移到最前面
pub fn open(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<App>();
        let picks = {
            let mut panel = lock(&state.preferences.panel);
            if let Some(panel) = panel.as_ref().filter(|p| p.alive()) {
                return panel.front();
            }
            let fonts = match app.path().resource_dir() {
                Ok(dir) => dir.join("fonts"),
                Err(e) => return eprintln!("找不到字型資料夾：{e}"),
            };
            lock(&state.preferences.unfolded).clear();
            match Panel::open(fonts, current(&app)) {
                Ok((opened, picks)) => {
                    *panel = Some(opened);
                    picks
                }
                Err(e) => return eprintln!("無法顯示設定視窗：{e}"),
            }
        };
        let mut listening = false;
        while let Ok(first) = picks.recv() {
            // 拖滑桿時會來得比套用快，只留同一項最新的
            let mut ids = vec![first];
            for id in picks.try_iter() {
                let key = |id: &str| id.split_once('=').map(|(key, _)| key.to_string());
                if ids.last().and_then(|last| key(last)) == key(&id) && id.contains('=') {
                    ids.pop();
                }
                ids.push(id);
            }
            for id in ids {
                match (id.strip_prefix(FOLD), id.as_str()) {
                    (Some(tab), _) => fold(&app, tab),
                    (_, LISTENING) => {
                        hotkeys::pause(&app);
                        listening = true;
                        continue;
                    }
                    (_, LISTENED) => {}
                    _ => crate::on_menu(&app, &id),
                }
                if id == LISTENED || id.starts_with(HOTKEY) {
                    hotkeys::register(&app);
                    listening = false;
                    refresh(&app);
                }
            }
        }
        // 還在等按鍵就關掉視窗，快捷鍵要還回去
        if listening {
            hotkeys::register(&app);
        }
    });
}

/// 展開一頁的「更多設定」，已經展開就收起
fn fold(app: &AppHandle, tab: &str) {
    let state = app.state::<App>();
    {
        let mut unfolded = lock(&state.preferences.unfolded);
        match unfolded.iter().position(|t| t == tab) {
            Some(i) => drop(unfolded.remove(i)),
            None => unfolded.push(tab.into()),
        }
    }
    refresh(app);
}

/// 設定在別的地方改了，視窗跟著更新
pub fn refresh(app: &AppHandle) {
    let state = app.state::<App>();
    let panel = lock(&state.preferences.panel);
    if let Some(panel) = panel.as_ref().filter(|p| p.alive()) {
        panel.show(current(app));
    }
}

fn current(app: &AppHandle) -> View {
    let state = app.state::<App>();
    let settings = state.settings();
    let hsl = sliders(&settings.color, *lock(&state.preferences.hsl));
    let unfolded = lock(&state.preferences.unfolded).clone();
    view(
        &settings,
        &state.report(),
        &state.taken_hotkeys(),
        hsl,
        // 開發時的執行檔不在安裝的位置，設定了也沒有意義
        (!cfg!(debug_assertions)).then(autostart::enabled),
        &app.package_info().version.to_string(),
        &|tab| unfolded.iter().any(|t| t == tab),
    )
}

/// 把「設定=值」套用到設定上；不認得的回傳 false
pub fn choose(s: &mut Settings, hsl: &mut [f64; 3], key: &str, value: &str) -> bool {
    let number = value.parse::<f64>().unwrap_or(0.0);
    match key {
        "language" => s.language = value.into(),
        "direction" => s.direction = value.into(),
        "font" => s.font = value.into(),
        "islandStyle" => s.island_style = value.into(),
        "islandShape" => s.island_shape = value.into(),
        "islandHide" => s.island_hide = value.into(),
        "lead" => s.lead = clamp_lead(number),
        "color" => {
            s.custom_color = value == "custom";
            match value {
                // 從現在的顏色開始調；封面的顏色每首不同，從白色開始
                "custom" if s.color == "cover" => s.color = "#ffffff".into(),
                "custom" => {}
                _ => s.color = value.into(),
            }
        }
        "hue" | "saturation" | "lightness" => {
            *hsl = tint(sliders(&s.color, *hsl), key, number);
            s.color = hex(*hsl);
            s.custom_color = true;
        }
        "lockedBackdrop" => s.locked_backdrop = number,
        "karaoke" => s.karaoke = value.into(),
        "material" => s.material = value.into(),
        "style" => {
            (s.tactical, s.soft) = (value != "glass", value == "soft");
            s.panels = value.into();
        }
        "panels" => s.panels = value.into(),
        "cover" => {
            s.side_cover = matches!(value, "both" | "full");
            s.window_cover = matches!(value, "both" | "window");
        }
        "maxLines" => s.max_lines = number as usize,
        "motion" => s.motion = value.into(),
        "otherFullscreen" => s.other_fullscreen = value.into(),
        _ => {
            let name = key.strip_prefix(HOTKEY);
            return name.is_some_and(|name| hotkeys::set(s, name, value));
        }
    }
    true
}

/// 顯示的按鈕隱藏起來，隱藏的放回去
pub fn toggle_tool(s: &mut Settings, tool: &str) {
    if s.tools.iter().any(|t| t == tool) {
        s.tools.retain(|t| t != tool);
    } else if TOOLS.iter().any(|t| t.1 == tool) {
        s.tools.push(tool.into());
    }
}

// ---------- 自訂顏色 ----------

/// 滑桿該停在哪裡：顏色沒被別的地方改過就照記得的，否則從色碼算
fn sliders(color: &str, known: [f64; 3]) -> [f64; 3] {
    if hex(known) == color {
        return known;
    }
    let [r, g, b] = rgb(color).map(|c| c as f64);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (light, wide) = ((most + least) / 2.0, most - least);
    if wide < 1e-6 {
        return [0.0, 0.0, light * 100.0];
    }
    let hue = if most == r {
        (g - b) / wide
    } else if most == g {
        (b - r) / wide + 2.0
    } else {
        (r - g) / wide + 4.0
    };
    let deep = wide / (1.0 - (2.0 * light - 1.0).abs());
    [(hue * 60.0).rem_euclid(360.0), deep * 100.0, light * 100.0]
}

/// 移動一條滑桿。從白色開始時，只動色相或彩度看不出變化，另外兩條要先讓出來
fn tint([hue, mut deep, mut light]: [f64; 3], key: &str, value: f64) -> [f64; 3] {
    if key == "lightness" {
        return [hue, deep, value];
    }
    light = light.clamp(15.0, 85.0);
    if key == "saturation" {
        return [hue, value, light];
    }
    if deep < 5.0 {
        deep = 100.0;
    }
    [value, deep, light]
}

fn mix([hue, deep, light]: [f64; 3]) -> [f32; 3] {
    let (deep, light) = (deep / 100.0, light / 100.0);
    let reach = deep * light.min(1.0 - light);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue / 30.0) % 12.0;
        (light - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) as f32
    })
}

fn hex(hsl: [f64; 3]) -> String {
    let [r, g, b] = mix(hsl).map(|c| (c * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

// ---------- 內容 ----------

fn view(
    s: &Settings,
    status: &Report,
    taken: &[&str],
    hsl: [f64; 3],
    autostart: Option<bool>,
    version: &str,
    unfolded: &dyn Fn(&str) -> bool,
) -> View {
    let item = |label: &str, note: &str, control| Item {
        label: label.into(),
        note: note.into(),
        control,
    };
    let options = |key: &str, list: &[(Words, &str)], current: &str| {
        let choice = |(label, value): &(Words, &str)| Choice {
            label: tr(*label).into(),
            id: format!("{key}={value}"),
            on: *value == current,
            color: None,
        };
        Control::Options(list.iter().map(choice).collect())
    };
    let actions = |list: &[(&str, &str)]| {
        let choice = |(label, id): &(&str, &str)| Choice {
            label: label.to_string(),
            id: id.to_string(),
            ..Default::default()
        };
        Control::Options(list.iter().map(choice).collect())
    };
    let switch = |id: &str, on| Control::Switch { id: id.into(), on };
    let slider = |key: &str, (least, most, step), value: f64, text: String| Control::Slider {
        key: key.into(),
        least,
        most,
        step,
        value,
        text,
        track: Vec::new(),
    };

    // 以前調過的顏色沒有另外記
    let custom = s.custom_color || s.color != "cover" && !COLORS.contains(&s.color.as_str());
    let mut colors: Vec<Choice> = COLORS
        .iter()
        .map(|hex| Choice {
            id: format!("color={hex}"),
            on: !custom && s.color == *hex,
            color: Some(rgb(hex)),
            ..Default::default()
        })
        .collect();
    colors.push(Choice {
        label: tr(["跟著封面", "From the cover", "ジャケットに合わせる"]).into(),
        id: "color=cover".into(),
        on: s.color == "cover",
        color: None,
    });
    colors.push(Choice {
        label: tr(["自訂", "Custom", "カスタム"]).into(),
        id: "color=custom".into(),
        on: custom,
        color: None,
    });
    let cover = match (s.side_cover, s.window_cover) {
        (true, true) => "both",
        (true, false) => "full",
        (false, true) => "window",
        (false, false) => "none",
    };
    let mut looks = vec![
        item(
            tr(["風格", "Style", "スタイル"]),
            tr([
                "歌詞、視窗和選單一起換。",
                "Changes the lyrics, windows, and menus together.",
                "歌詞、ウィンドウ、メニューをまとめて変えます。",
            ]),
            options("style", &STYLES, s.style()),
        ),
        item(
            tr(["字體", "Font", "フォント"]),
            tr([
                "預設會跟著風格和歌曲的語言。",
                "Default follows the style and the song's language.",
                "既定は、スタイルと曲の言語に合わせます。",
            ]),
            options("font", &FONTS, &s.font),
        ),
        item(
            tr(["文字顏色", "Text color", "文字の色"]),
            "",
            Control::Options(colors),
        ),
    ];
    if custom {
        for (label, key, i, most) in [
            (tr(["色相", "Hue", "色相"]), "hue", 0, 360.0),
            (tr(["彩度", "Saturation", "彩度"]), "saturation", 1, 100.0),
            (tr(["亮度", "Lightness", "明るさ"]), "lightness", 2, 100.0),
        ] {
            let at = |part: f64| {
                let mut hsl = match key {
                    "hue" => [0.0, 85.0, 65.0],
                    _ => hsl,
                };
                hsl[i] = part * most;
                mix(hsl)
            };
            looks.push(item(
                label,
                "",
                Control::Slider {
                    key: key.into(),
                    least: 0.0,
                    most,
                    step: 1.0,
                    value: hsl[i],
                    text: match i {
                        0 => format!("{:.0}°", hsl[i]),
                        _ => format!("{:.0}%", hsl[i]),
                    },
                    track: (0..32).map(|k| at(k as f64 / 31.0)).collect(),
                },
            ));
        }
    }
    looks.push(item(
        tr(["專輯封面", "Album cover", "ジャケット"]),
        "",
        options("cover", &COVERS, cover),
    ));
    let more_looks = vec![
        item(
            tr(["視窗和選單", "Window style", "画面とメニュー"]),
            tr([
                "想和歌詞不同時再改。玻璃的樣子，截圖拍不到。",
                "Only if it should differ from the lyrics. Glass does not appear in screenshots.",
                "歌詞と別にしたいときだけ。ガラスはスクリーンショットに写りません。",
            ]),
            options("panels", &STYLES, &s.panels),
        ),
        item(
            tr(["歌詞質感", "Text material", "文字の質感"]),
            tr([
                "小視窗用玻璃時，截圖拍不到歌詞。",
                "With glass, lyrics in the small window do not appear in screenshots.",
                "ガラスにすると、小さいウィンドウの歌詞はスクリーンショットに写りません。",
            ]),
            options("material", &MATERIALS, &s.material),
        ),
        item(
            tr(["鎖定時的背景", "Locked backdrop", "ロック中の背景"]),
            "",
            options("lockedBackdrop", &BACKDROPS, &s.locked_backdrop.to_string()),
        ),
        item(
            tr(["畫面上的按鈕", "Buttons", "画面のボタン"]),
            tr([
                "小視窗和靈動島要放哪些。鎖定一定會在。",
                "Shown on the window and the island. Lock always stays.",
                "ウィンドウとアイランドに表示します。ロックは常に表示。",
            ]),
            Control::Options(
                TOOLS
                    .iter()
                    .map(|(label, tool)| Choice {
                        label: tr(*label).into(),
                        id: format!("{TOOL}{tool}"),
                        on: s.tools.iter().any(|t| t == tool),
                        color: None,
                    })
                    .collect(),
            ),
        ),
    ];

    let island = vec![
        item(
            tr(["底色", "Background", "背景の色"]),
            tr([
                "從歌詞上的按鈕或系統匣，換到靈動島。",
                "Switch to the island from the lyrics or the tray menu.",
                "歌詞のボタンか通知領域から、アイランドに切り替えます。",
            ]),
            options("islandStyle", &ISLAND_STYLES, &s.island_style),
        ),
        item(
            tr(["形狀", "Shape", "形"]),
            "",
            options(
                "islandShape",
                match s.tactical && !s.soft {
                    true => &CUT_SHAPES,
                    false => &ISLAND_SHAPES,
                },
                &s.island_shape,
            ),
        ),
        item(
            tr(["往上隱藏", "Hide at the top", "上に隠す"]),
            tr([
                "隱藏時，滑鼠碰到螢幕上緣就會滑下來。",
                "Touch the top edge of the screen to show it.",
                "画面の上端にマウスを当てると下りてきます。",
            ]),
            options("islandHide", &ISLAND_HIDES, &s.island_hide),
        ),
    ];

    let side = match s.lead {
        l if l > 0.0 => tr(["提前 ", "Early ", "早く "]),
        l if l < 0.0 => tr(["延後 ", "Late ", "遅く "]),
        _ => "",
    };
    let words = vec![
        item(
            tr(["換歌詞", "Change lyrics", "歌詞を変更"]),
            tr([
                "找不到或不對時，換一份、自己搜尋，或匯入 LRC 檔。",
                "For missing or wrong lyrics.",
                "見つからないときや違うときに使います。",
            ]),
            actions(&[(tr(["打開", "Open", "開く"]), "findLyrics")]),
        ),
        item(
            tr(["這首歌的時間", "This song", "この曲の時間"]),
            tr([
                "每首歌分開記住。",
                "Remembered for each song.",
                "曲ごとに記憶します。",
            ]),
            actions(&[
                (
                    tr(["提前 0.1 秒", "0.1 s earlier", "0.1 秒早く"]),
                    "earlier",
                ),
                (tr(["延後 0.1 秒", "0.1 s later", "0.1 秒遅く"]), "later"),
                (tr(["歸零", "Reset", "リセット"]), "resetLead"),
            ]),
        ),
        item(
            tr(["翻譯和拼音", "Small lines", "訳とローマ字"]),
            tr([
                "寫在歌詞旁邊，只有部分歌曲有。",
                "Shown next to the lyrics, for some songs.",
                "歌詞の横に表示します。一部の曲だけにあります。",
            ]),
            Control::Options(vec![
                Choice {
                    label: tr(["中文翻譯", "Chinese translation", "中国語訳"]).into(),
                    id: "translation".into(),
                    on: s.translation,
                    color: None,
                },
                Choice {
                    label: tr(["羅馬拼音", "Romanization", "ローマ字"]).into(),
                    id: "roman".into(),
                    on: s.roman,
                    color: None,
                },
            ]),
        ),
        item(
            tr(["逐字提示", "Word highlight", "文字ごとの強調"]),
            &timing(status),
            options("karaoke", &KARAOKE, &s.karaoke),
        ),
    ];
    let more_words = vec![
        item(
            tr(["顯示句數", "Lines shown", "表示する行数"]),
            "",
            options("maxLines", &LINES, &s.max_lines.to_string()),
        ),
        item(
            tr(["方向", "Direction", "文字の向き"]),
            tr([
                "自動時，沒有英文的日文歌用直式。",
                "Automatic sets Japanese songs without English words vertically.",
                "自動では、英語を含まない日本語の曲を縦書きにします。",
            ]),
            options("direction", &DIRECTIONS, &s.direction),
        ),
        item(
            tr(["換句動畫", "Line animation", "行送りの動き"]),
            "",
            options("motion", &MOTIONS, &s.motion),
        ),
        item(
            tr(["所有歌的時間", "All songs", "すべての曲の時間"]),
            tr([
                "藍牙耳機的聲音比較慢時，可以全部一起延後。",
                "Delay every song when Bluetooth headphones lag behind.",
                "Bluetooth イヤホンの音が遅れるとき、まとめて遅らせます。",
            ]),
            slider(
                "lead",
                (-settings::MAX_LEAD, settings::MAX_LEAD, 0.1),
                s.lead,
                format!("{side}{:.1}s", s.lead.abs()),
            ),
        ),
    ];

    let how = item(
        tr(["快捷鍵", "Shortcuts", "キー操作"]),
        tr([
            "點一組，再按新的按鍵。",
            "Click one, then press the new keys.",
            "選んでから、新しいキーを押します。",
        ]),
        actions(&[(
            tr(["恢復預設", "Restore defaults", "既定に戻す"]),
            "resetHotkeys",
        )]),
    );
    let mut keyboard = vec![how];
    keyboard.extend(hotkeys::HOTKEYS.iter().map(|(name, _, label)| {
        let keys = hotkeys::keys(s, name);
        let note = match taken.contains(name) && !keys.is_empty() {
            true => tr([
                "被其他程式占用，請換一組。",
                "Used by another app. Pick another one.",
                "ほかのアプリが使用中です。別のキーにしてください。",
            ]),
            false => "",
        };
        item(
            tr(*label),
            note,
            Control::Keys {
                key: format!("{HOTKEY}{name}"),
                text: keys.into(),
            },
        )
    }));
    let mut general = vec![item(
        tr(["語言", "Language", "言語"]),
        "",
        options("language", &LANGUAGES, &s.language),
    )];
    if let Some(on) = autostart {
        general.push(item(
            tr(["開機時自動啟動", "Start with PC", "自動で起動"]),
            "",
            switch("autostart", on),
        ));
    }
    general.push(item(
        &say!(
            "版本 {version}",
            "Version {version}",
            "バージョン {version}"
        ),
        "",
        actions(&[
            (tr(["這版的更新內容", "What's new", "更新内容"]), "whatsNew"),
            (
                tr(["檢查更新", "Check for updates", "更新を確認"]),
                "update",
            ),
        ]),
    ));

    let mut more_general = vec![item(
        tr(["永遠在最上層", "Always on top", "常に手前に表示"]),
        tr([
            "關掉後被蓋住時，從系統匣叫回來。",
            "When off, bring covered lyrics back from the tray.",
            "オフのとき、隠れた歌詞は通知領域から呼び戻せます。",
        ]),
        switch("alwaysOnTop", s.always_on_top),
    )];
    more_general.push(item(
        tr(["其他程式全螢幕時", "Full-screen apps", "全画面アプリ中"]),
        "",
        options("otherFullscreen", &OTHERS, &s.other_fullscreen),
    ));
    more_general.push(item(
        tr(["視窗位置", "Window position", "ウィンドウの位置"]),
        tr([
            "找不到歌詞時，移回主螢幕預設的位置。",
            "Moves lost lyrics back to the main screen.",
            "見つからない歌詞を、メイン画面の既定の位置に戻します。",
        ]),
        actions(&[(tr(["重設", "Reset", "リセット"]), "resetPosition")]),
    ));
    more_general.extend(keyboard);

    let tab = |name: &str, items| Tab {
        name: name.into(),
        items,
    };
    View {
        title: tr(["設定", "Settings", "設定"]).into(),
        tabs: vec![
            tab(
                tr(["外觀", "Appearance", "外観"]),
                folded(looks, more_looks, "looks", unfolded("looks")),
            ),
            tab(
                tr(["歌詞", "Lyrics", "歌詞"]),
                folded(words, more_words, "words", unfolded("words")),
            ),
            tab(tr(["靈動島", "Island", "アイランド"]), island),
            tab(
                tr(["一般", "General", "一般"]),
                folded(general, more_general, "general", unfolded("general")),
            ),
        ],
    }
}

/// 常用的下面接一列「更多設定」，寫著裡面有什麼；展開後少用的排在它下面
fn folded(mut items: Vec<Item>, more: Vec<Item>, tab: &str, open: bool) -> Vec<Item> {
    let mut names: Vec<&str> = Vec::new();
    for item in &more {
        // 快捷鍵只寫一次，不用每一組都列出來
        if let Control::Keys { .. } = item.control {
            continue;
        }
        let name = item.label.as_str();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let title = match open {
        true => tr(["收起", "Show less", "閉じる"]),
        false => tr(["更多設定", "More settings", "その他の設定"]),
    };
    items.push(Item {
        label: String::new(),
        note: String::new(),
        control: Control::Rows(vec![Row {
            title: title.into(),
            note: names.join(tr(["、", ", ", "、"])),
            id: format!("{FOLD}{tab}"),
            on: false,
        }]),
    });
    if open {
        items.extend(more);
    }
    items
}

fn timing(s: &Report) -> String {
    match (s.exact, s.source) {
        (Some(true), Some(source)) => say!(
            "這首的時間是精準的，來自 {source}。",
            "This song has exact timing from {source}.",
            "この曲の時刻は正確です（{source}）。"
        ),
        (Some(true), None) => tr([
            "這首的時間是精準的。",
            "This song has exact timing.",
            "この曲の時刻は正確です。",
        ])
        .into(),
        (Some(_), _) => tr([
            "這首的時間是推算的。",
            "The timing of this song is estimated.",
            "この曲の時刻は推定です。",
        ])
        .into(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 全部展開的樣子
    fn sample(s: &Settings) -> View {
        sample_with(s, true)
    }

    fn sample_with(s: &Settings, open: bool) -> View {
        let report = Report {
            exact: Some(true),
            source: Some("AMLL"),
            ..Default::default()
        };
        let hsl = sliders(&s.color, [0.0; 3]);
        view(s, &report, &["later"], hsl, Some(true), "9.9.9", &|_| open)
    }

    fn controls(view: &View) -> impl Iterator<Item = &Control> {
        view.tabs.iter().flat_map(|t| &t.items).map(|i| &i.control)
    }

    /// 左邊全白、右邊是彩色條紋的桌面
    fn desktop(x: f32, y: f32) -> [u8; 3] {
        let v = |f: f32| ((x * f + y * 0.03).sin() * 110.0 + 128.0) as u8;
        match x < 330.0 {
            true => [255; 3],
            false => [v(0.03), v(0.05), v(0.02)],
        }
    }

    #[test]
    fn every_choice_changes_the_setting_it_shows() {
        // 選了卻沒有生效，或生效了卻沒有標示，使用者會以為壞了
        let start = Settings::default();
        for control in controls(&sample(&start)) {
            let Control::Options(choices) = control else {
                continue;
            };
            for choice in choices.iter().filter(|c| c.id.contains('=')) {
                let mut s = start.clone();
                let (key, value) = choice.id.split_once('=').unwrap();
                assert!(choose(&mut s, &mut [0.0; 3], key, value), "{}", choice.id);
                let after = sample(&s);
                let on: Vec<&str> = controls(&after)
                    .filter_map(|c| match c {
                        Control::Options(list) => Some(list),
                        _ => None,
                    })
                    .flatten()
                    .filter(|c| c.on && c.id.starts_with(&format!("{key}=")))
                    .map(|c| c.id.as_str())
                    .collect();
                assert_eq!(on, [choice.id.as_str()]);
            }
        }
    }

    #[test]
    fn every_slider_changes_the_setting_it_shows() {
        let start = Settings {
            custom_color: true,
            ..Default::default()
        };
        for control in controls(&sample(&start)) {
            let Control::Slider {
                key,
                least,
                most,
                step,
                value,
                ..
            } = control
            else {
                continue;
            };
            assert!((least..=most).contains(&value), "{key}");
            let to = least + ((most - least) * 0.2 / step).round() * step;
            let mut s = start.clone();
            assert!(choose(&mut s, &mut [0.0; 3], key, &to.to_string()));
            assert_ne!(s, start, "{key}");
            let mut hsl = [0.0; 3];
            choose(&mut s, &mut hsl, key, &to.to_string());
            let after = view(&s, &Report::default(), &[], hsl, None, "", &|_| true);
            let shown = controls(&after).any(|c| match c {
                Control::Slider { key: k, value, .. } => k == key && (value - to).abs() < 0.01,
                _ => false,
            });
            assert!(shown, "{key}");
        }
    }

    #[test]
    fn switches_and_buttons_use_known_commands() {
        let view = sample(&Settings::default());
        let ids: Vec<&str> = controls(&view)
            .flat_map(|c| match c {
                Control::Options(list) => list.iter().map(|c| c.id.as_str()).collect(),
                Control::Switch { id, .. } => vec![id.as_str()],
                _ => Vec::new(),
            })
            .filter(|id| !id.contains('='))
            .collect();
        // 和 lib.rs 的 run_command 一致
        assert_eq!(
            ids,
            [
                "tool:size",
                "tool:next",
                "tool:settings",
                "tool:island",
                "tool:fullscreen",
                "tool:lead",
                "tool:font",
                "findLyrics",
                "earlier",
                "later",
                "resetLead",
                "translation",
                "roman",
                "autostart",
                "whatsNew",
                "update",
                "alwaysOnTop",
                "resetPosition",
                "resetHotkeys"
            ]
        );
    }

    #[test]
    fn buttons_on_the_lyrics_can_be_picked_one_by_one() {
        let mut s = Settings::default();
        for (_, tool) in TOOLS {
            let had = s.tools.iter().any(|t| t == tool);
            toggle_tool(&mut s, tool);
            assert_ne!(s.tools.iter().any(|t| t == tool), had, "{tool}");
            toggle_tool(&mut s, tool);
            assert_eq!(s.tools.iter().filter(|t| *t == tool).count(), had as usize);
        }
        toggle_tool(&mut s, "unknown");
        assert_eq!(s.tools.len(), Settings::default().tools.len());
    }

    #[test]
    fn every_hotkey_can_be_changed_and_turned_off() {
        let mut s = Settings::default();
        let shown = |s: &Settings| -> Vec<(String, String)> {
            let keys = |c: &Control| match c {
                Control::Keys { key, text } => Some((key.clone(), text.clone())),
                _ => None,
            };
            controls(&sample(s)).filter_map(keys).collect()
        };
        let all = shown(&s);
        assert_eq!(all.len(), hotkeys::HOTKEYS.len());
        for (i, (key, _)) in all.iter().enumerate() {
            for new in [format!("Ctrl+Shift+F{}", i + 1), String::new()] {
                assert!(choose(&mut s, &mut [0.0; 3], key, &new));
                assert_eq!(shown(&s)[i], (key.clone(), new));
            }
        }
    }

    #[test]
    fn rarely_used_settings_are_folded_away_but_named() {
        let s = Settings::default();
        let (short, long) = (sample_with(&s, false), sample_with(&s, true));
        let mut folds = 0;
        for (short, long) in short.tabs.iter().zip(&long.tabs) {
            let Some(at) = short
                .items
                .iter()
                .position(|i| matches!(i.control, Control::Rows(_)))
            else {
                assert_eq!(short, long);
                continue;
            };
            folds += 1;
            // 收起時它是最後一列；展開後位置不變，滑鼠不用移動就能再收起
            assert_eq!(at + 1, short.items.len());
            assert_eq!(short.items[..at], long.items[..at]);
            let Control::Rows(rows) = &long.items[at].control else {
                panic!("展開後那一列不見了");
            };
            assert!(rows[0].id.starts_with(FOLD) && !rows[0].id.contains('='));
            assert!(long.items.len() > at + 1);
            for item in &long.items[at + 1..] {
                let key = matches!(&item.control, Control::Keys { .. });
                assert!(key || rows[0].note.contains(&item.label), "{}", item.label);
            }
        }
        assert_eq!(folds, 3);
    }

    #[test]
    fn custom_colors_survive_the_trip_and_sliders_do_not_jump() {
        for color in COLORS.iter().chain(&["#123456", "#000000", "#ff0000"]) {
            assert_eq!(hex(sliders(color, [0.0, 50.0, 50.0])), *color);
        }
        // 從白色動色相要看得出顏色
        let (mut s, mut hsl) = (Settings::default(), [0.0; 3]);
        choose(&mut s, &mut hsl, "hue", "120");
        let [r, g, b] = rgb(&s.color);
        assert!(g > r + 0.2 && g > b + 0.2, "{}", s.color);
        // 彩度降到 0 再拉回來，色相還在
        choose(&mut s, &mut hsl, "saturation", "0");
        assert_eq!(sliders(&s.color, hsl)[0], 120.0);
        choose(&mut s, &mut hsl, "saturation", "80");
        let [r, g, _] = rgb(&s.color);
        assert!(g > r + 0.1);
        // 在別的地方換了顏色，就照新的
        assert_ne!(sliders("#ffe08a", hsl)[0], 120.0);
    }

    #[test]
    fn the_three_styles_can_be_picked_and_shown() {
        let (mut s, mut hsl) = (Settings::default(), [0.0; 3]);
        for (_, value) in STYLES {
            assert!(choose(&mut s, &mut hsl, "style", value));
            assert_eq!(s.style(), value);
            assert_eq!(s.soft(), value == "soft");
            assert_eq!(s.panels, value, "視窗和選單跟著換");
        }
        assert!(!s.tactical);
        // 視窗另外選，歌詞不變
        choose(&mut s, &mut hsl, "panels", "tactical");
        assert!(!s.tactical && s.panels == "tactical");
    }

    #[test]
    fn color_sliders_show_only_for_a_custom_color() {
        let sliders = |s: &Settings| {
            let count =
                |c: &&Control| matches!(c, Control::Slider { track, .. } if !track.is_empty());
            controls(&sample(s)).filter(count).count()
        };
        let (mut s, mut hsl) = (Settings::default(), [0.0; 3]);
        assert_eq!(sliders(&s), 0);
        choose(&mut s, &mut hsl, "color", "custom");
        assert_eq!((sliders(&s), s.color.as_str()), (3, "#ffffff"));
        // 拉到和現成的顏色一樣時，滑桿不能突然不見
        choose(&mut s, &mut hsl, "lightness", "50");
        choose(&mut s, &mut hsl, "lightness", "100");
        assert_eq!((sliders(&s), s.color.as_str()), (3, "#ffffff"));
        choose(&mut s, &mut hsl, "color", "cover");
        assert_eq!(sliders(&s), 0);
        // 以前調過的顏色
        s.color = "#123456".into();
        assert_eq!(sliders(&s), 3);
    }

    #[test]
    fn every_language_is_complete_and_its_labels_fit() {
        use crate::render::{lang, painter::label_style, panel::sample_picture, testing::*};
        let han = |t: &str| t.chars().any(|c| ('\u{3040}'..='\u{9fff}').contains(&c));
        let bench = &mut Bench::new();
        for (code, _, _) in LANGS {
            lang::set(code);
            let shown = sample(&Settings::default());
            for item in shown.tabs.iter().flat_map(|t| &t.items) {
                // 換行的話會和上下的項目疊在一起；標籤的字比 label_style 大一點
                let style = label_style(f32::MAX);
                let width = bench.painter.text.measure(&item.label, &style).unwrap().0;
                assert!(width * 14.0 / 13.0 < 118.0, "{code} {}", item.label);
                if code == "en" {
                    assert!(!han(&item.label) && !han(&item.note), "{}", item.label);
                }
            }
            for tab in 0..shown.tabs.len() {
                let long = sample_picture(&bench.painter.text, shown.clone(), tab, 1.0);
                let photo = back(long.size, desktop);
                bench.look(&photo, long.size);
                let name = format!("settings-{code}-{tab}-more");
                save(&name, long.size, &bench.render(&photo, &long));
                let short = sample_with(&Settings::default(), false);
                let picture = sample_picture(&bench.painter.text, short, tab, 1.0);
                let photo = back(picture.size, desktop);
                bench.look(&photo, picture.size);
                let name = format!("settings-{code}-{tab}");
                save(&name, picture.size, &bench.render(&photo, &picture));
            }
        }
    }

    /// 說明頁（images）用的圖，存在 target/showcase
    #[test]
    fn showcase_of_the_panel() {
        use crate::render::{
            lang,
            panel::sample_picture,
            testing::{back, save, Bench},
        };
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/target/showcase");
        std::fs::create_dir_all(folder).unwrap();
        let bench = &mut Bench::new();
        let s = Settings::default();
        for code in ["zh", "en", "ja"] {
            lang::set(code);
            let picture = sample_picture(&bench.painter.text, sample_with(&s, false), 0, 1.0);
            let photo = back(picture.size, |_, _| [30, 36, 58]);
            save(
                &format!("../showcase/industrial-settings-{code}"),
                picture.size,
                &bench.render(&photo, &picture),
            );
        }
    }

    #[test]
    fn previews_of_the_panel() {
        use crate::render::{
            panel::sample_picture,
            tactical,
            testing::{back, save, Bench},
        };
        let bench = &mut Bench::new();
        let mut s = Settings {
            color: "#a5d8ff".into(),
            ..Default::default()
        };
        for tab in 0..sample(&s).tabs.len() {
            for scale in [1.0, 1.5] {
                let picture = sample_picture(&bench.painter.text, sample(&s), tab, scale);
                let photo = back(picture.size, desktop);
                bench.look(&photo, picture.size);
                let name = format!("settings-{tab}-{scale}");
                save(&name, picture.size, &bench.render(&photo, &picture));
            }
        }
        for style in ["soft", "glass"] {
            tactical::set(style);
            s.panels = style.into();
            for tab in 0..sample(&s).tabs.len() {
                let picture = sample_picture(&bench.painter.text, sample(&s), tab, 1.0);
                let photo = back(picture.size, desktop);
                bench.look(&photo, picture.size);
                let name = format!("settings-{style}-{tab}");
                save(&name, picture.size, &bench.render(&photo, &picture));
            }
        }
        s.color = "cover".into();
        let picture = sample_picture(&bench.painter.text, sample(&s), 0, 1.0);
        let photo = back(picture.size, desktop);
        bench.look(&photo, picture.size);
        save(
            "settings-cover",
            picture.size,
            &bench.render(&photo, &picture),
        );
    }
}
