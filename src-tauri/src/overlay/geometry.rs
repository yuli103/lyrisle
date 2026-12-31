//! 視窗裡每個東西的位置。單位是縮放前的 px，只看視窗大小與狀態，不碰繪製。

use crate::{
    hotkeys,
    render::{lang::tr, painter::Rect, say},
    settings::{Layout, Settings},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    pub w: f32,
    pub h: f32,
    /// 直式版面
    pub vertical: bool,
    pub unlocked: bool,
    /// 占滿螢幕
    pub full: bool,
    /// 固定在螢幕正上方
    pub island: bool,
    /// 想在旁邊一直放著封面
    pub side: bool,
    /// 小視窗的上下緣留給戰術介面的標籤和時間軸
    pub strips: bool,
    /// 戰術玻璃：圓角更大
    pub soft: bool,
}

/// 工具列上的按鈕，依出現的順序
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// 調字級：按下去換成滑桿
    Size,
    /// 滑桿本身。不在按鈕裡，只用來記住正在拖
    Slider,
    Later,
    Earlier,
    Font,
    Next,
    Lock,
    /// 鎖定時滑鼠停一下才出現的那個，不在工具列上
    Unlock,
    Fullscreen,
    Exit,
    Settings,
    Island,
    Undock,
    /// 收放旁邊的封面
    Fold {
        open: bool,
        above: bool,
    },
}

impl Tool {
    pub fn command(self) -> &'static str {
        match self {
            // 在 Scene 裡處理，不用通知外面
            Tool::Size | Tool::Slider => "",
            Tool::Later => "later",
            Tool::Earlier => "earlier",
            Tool::Font => "nextFont",
            Tool::Next => "nextVersion",
            Tool::Lock | Tool::Unlock => "lock",
            Tool::Fullscreen => "fullscreen",
            Tool::Exit => "exitFullscreen",
            Tool::Settings => "settings",
            Tool::Island | Tool::Undock => "island",
            Tool::Fold { .. } => "foldCover",
        }
    }

    /// 按住會連續調整
    pub fn repeats(self) -> bool {
        matches!(self, Tool::Later | Tool::Earlier)
    }

    /// 滑鼠停在按鈕上的說明，快捷鍵照設定寫；關掉的就不寫
    pub fn tip(self, s: &Settings) -> String {
        let keys = match self {
            Tool::Exit => "Esc",
            _ => hotkeys::keys(s, self.command()),
        };
        if self == Tool::Lock {
            let text = tr([
                "鎖定後滑鼠會穿透，按住右鍵仍可拖動。滑鼠停在歌詞上會出現解鎖按鈕，",
                "Lock: clicks pass through, and you can still drag with the right button. Rest the mouse on the lyrics for an unlock button. ",
                "ロック中はクリックが後ろに届きます。右ボタンでドラッグは可能。歌詞の上でマウスを止めると解除ボタンが出ます。",
            ]);
            let how = match keys {
                "" => tr([
                    "也可以點系統匣圖示",
                    "The tray icon also unlocks",
                    "通知領域のアイコンでも解除できます",
                ])
                .to_string(),
                _ => say!(
                    "也可以按 {keys}",
                    "{keys} also unlocks",
                    "{keys} でも解除できます"
                ),
            };
            return format!("{text}{how}");
        }
        match (self.words(), keys) {
            (words, "") => words.into(),
            (words, _) => say!("{words}（{keys}）", "{words} ({keys})", "{words}（{keys}）"),
        }
    }

    fn words(self) -> &'static str {
        match self {
            Tool::Size => tr([
                "字級：按一下，拉滑桿調整",
                "Text size: click, then drag the slider",
                "文字サイズ：クリックしてスライダーで調整",
            ]),
            Tool::Slider => "",
            Tool::Later => tr([
                "歌詞延後，按住可連續調整",
                "Lyrics later. Hold to keep going",
                "歌詞を遅く。押し続けると連続で変わります",
            ]),
            Tool::Earlier => tr([
                "歌詞提前，按住可連續調整",
                "Lyrics earlier. Hold to keep going",
                "歌詞を早く。押し続けると連続で変わります",
            ]),
            Tool::Font => tr(["換字體", "Change font", "フォントを変更"]),
            Tool::Next => tr([
                "換歌詞：歌詞不對時換成下一份，會記住你選的",
                "Change lyrics: try the next match if these are wrong. Your choice is remembered",
                "歌詞を変更：違うときは次の候補に替えます。選んだものは記憶します",
            ]),
            // 說明要接著寫怎麼解鎖，在 tip 裡
            Tool::Lock => "",
            Tool::Unlock => tr(["解鎖歌詞", "Unlock the lyrics", "ロックを解除"]),
            Tool::Fullscreen => tr([
                "全螢幕，也可以在歌詞上連按兩下",
                "Full screen, or double-click the lyrics",
                "全画面。歌詞のダブルクリックでも切り替え",
            ]),
            Tool::Exit => tr(["離開全螢幕", "Leave full screen", "全画面を終了"]),
            Tool::Settings => tr(["設定", "Settings", "設定"]),
            Tool::Island => tr([
                "靈動島：固定到螢幕正上方",
                "Island: pin to the top of the screen",
                "アイランド表示：画面の上端に固定",
            ]),
            Tool::Undock => tr([
                "回到歌詞視窗",
                "Back to the lyrics window",
                "歌詞ウィンドウに戻す",
            ]),
            Tool::Fold { open: true, .. } => tr(["收起封面", "Hide the cover", "ジャケットを隠す"]),
            Tool::Fold { .. } => tr(["顯示封面", "Show the cover", "ジャケットを表示"]),
        }
    }

    /// 圖示來自 Lucide（https://lucide.dev，ISC 授權）
    pub fn icon(self) -> &'static str {
        match self {
            Tool::Size => {
                r#"<path d="M21 14h-5"/><path d="M16 16v-3.5a2.5 2.5 0 0 1 5 0V16"/><path d="M4.5 13h6"/><path d="m3 16 4.5-9 4.5 9"/>"#
            }
            Tool::Slider => "",
            Tool::Later => r#"<path d="m11 17-5-5 5-5"/><path d="m18 17-5-5 5-5"/>"#,
            Tool::Earlier => r#"<path d="m6 17 5-5-5-5"/><path d="m13 17 5-5-5-5"/>"#,
            Tool::Font => {
                r#"<path d="M12 4v16"/><path d="M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2"/><path d="M9 20h6"/>"#
            }
            Tool::Next => {
                r#"<path d="M16 5H3"/><path d="M11 12H3"/><path d="M11 19H3"/><path d="M21 16V5"/><circle cx="18" cy="16" r="3"/>"#
            }
            Tool::Lock => {
                r#"<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>"#
            }
            Tool::Unlock => {
                r#"<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 9.9-1"/>"#
            }
            Tool::Fullscreen => {
                r#"<path d="M8 3H5a2 2 0 0 0-2 2v3"/><path d="M21 8V5a2 2 0 0 0-2-2h-3"/><path d="M3 16v3a2 2 0 0 0 2 2h3"/><path d="M16 21h3a2 2 0 0 0 2-2v-3"/>"#
            }
            Tool::Exit => {
                r#"<path d="M8 3v3a2 2 0 0 1-2 2H3"/><path d="M21 8h-3a2 2 0 0 1-2-2V3"/><path d="M3 16h3a2 2 0 0 1 2 2v3"/><path d="M16 21v-3a2 2 0 0 1 2-2h3"/>"#
            }
            Tool::Settings => {
                r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#
            }
            Tool::Island => {
                r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/>"#
            }
            Tool::Undock => {
                r#"<rect x="2" y="4" width="20" height="16" rx="2"/><path d="M10 4v4"/><path d="M2 8h20"/><path d="M6 4v4"/>"#
            }
            Tool::Fold { open, above } => match (open, above) {
                (true, false) => r#"<path d="m15 18-6-6 6-6"/>"#,
                (false, false) => r#"<path d="m9 18 6-6-6-6"/>"#,
                (true, true) => r#"<path d="m18 15-6-6-6 6"/>"#,
                (false, true) => r#"<path d="m6 9 6 6 6-6"/>"#,
            },
        }
    }
}

/// 工具列上會變的文字
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values {
    /// 小視窗和靈動島要放哪些按鈕；占滿螢幕時全部都放
    pub tools: Vec<String>,
    /// 正在調字級，整排按鈕換成滑桿
    pub sizing: bool,
    pub size: String,
    pub lead: String,
    pub font: String,
    pub version: String,
    /// 占滿螢幕又沒有封面時，歌名寫在工具列
    pub song: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Toolbar {
    pub rect: Rect,
    pub buttons: Vec<(Tool, Rect, String)>,
    pub values: Vec<(String, Rect)>,
    /// 歌名的位置，也可以抓著拖曳；放不下就沒有
    pub song: Option<Rect>,
    /// 調字級的滑桿，可以按的範圍
    pub slider: Option<Rect>,
}

impl Toolbar {
    fn rects(&mut self) -> impl Iterator<Item = &mut Rect> {
        let buttons = self.buttons.iter_mut().map(|b| &mut b.1);
        let values = self.values.iter_mut().map(|v| &mut v.1);
        let others = self.song.iter_mut().chain(&mut self.slider);
        buttons.chain(values).chain(others).chain([&mut self.rect])
    }

    pub fn shift(&mut self, dx: f32, dy: f32) {
        for r in self.rects() {
            r.x += dx;
            r.y += dy;
        }
    }

    /// 連位置一起放大
    fn enlarge(&mut self, k: f32) {
        for r in self.rects() {
            *r = Rect::new(r.x * k, r.y * k, r.w * k, r.h * k);
        }
    }

    /// 在 area 裡放滑桿。左邊留著按鈕，再按一次就收起來；太窄時都給滑桿
    fn slide(&mut self, area: Rect, button: f32, size: &str) {
        let y = area.y + (area.h - button) / 2.0;
        let (mut x, mut end) = (area.x, area.x + area.w);
        if area.w >= 120.0 {
            let rect = Rect::new(x, y, button, button);
            self.buttons.push((Tool::Size, rect, String::new()));
            x += button + 6.0;
        }
        if area.w >= 170.0 {
            end -= 44.0;
            let rect = Rect::new(end, y, 44.0, button);
            self.values.push((size.into(), rect));
            end -= 6.0;
        }
        self.slider = Some(Rect::new(x, y, end - x, button));
    }

    /// 從 from 變成現在的樣子，走了 k。同一個按鈕滑過去，新的從小變大
    pub fn between(&self, from: &Self, k: f32) -> Self {
        if k >= 1.0 {
            return self.clone();
        }
        let mut out = self.clone();
        for (tool, rect, _) in &mut out.buttons {
            let old = from
                .buttons
                .iter()
                .find(|b| std::mem::discriminant(&b.0) == std::mem::discriminant(tool));
            *rect = match old {
                Some(old) => old.1.mix(rect, k),
                None => rect.zoom(0.5 + 0.5 * k),
            };
        }
        for (i, (_, rect)) in out.values.iter_mut().enumerate() {
            if let Some(old) = from.values.get(i) {
                *rect = old.1.mix(rect, k);
            }
        }
        if let (Some(rect), Some(old)) = (&mut out.song, from.song) {
            *rect = old.mix(rect, k);
        }
        out.rect = from.rect.mix(&out.rect, k);
        out
    }

    /// 按鈕和寬度一樣，只差在位置
    pub fn like(&self, other: &Self) -> bool {
        let sizes = |t: &Self| {
            let buttons = t.buttons.iter().map(|b| (b.0, b.1.w));
            (t.slider.is_some(), buttons.collect::<Vec<_>>())
        };
        sizes(self) == sizes(other) && (self.rect.w - other.rect.w).abs() < 0.5
    }
}

/// 工具列上的一個東西和它的寬度
#[derive(Clone)]
enum Part {
    Button(Tool, f32, String),
    Value(String, f32),
}

/// 靠在一起、不能拆開換行的按鈕
#[derive(Clone)]
struct Group {
    /// 放不下時從數字大的開始拿掉，0 一定留著
    rank: u8,
    parts: Vec<Part>,
}

impl Group {
    fn width(&self) -> f32 {
        let width = |p: &Part| match p {
            Part::Button(_, w, _) | Part::Value(_, w) => *w,
        };
        self.parts.iter().map(width).sum()
    }

    fn wordy(&self) -> bool {
        let word = |p: &Part| match p {
            Part::Button(_, _, text) => !text.is_empty(),
            Part::Value(..) => true,
        };
        self.parts.iter().any(word)
    }
}

pub struct Credit {
    pub art: f32,
    pub gap: f32,
    pub size: f32,
    /// 歌名在封面下方
    pub below: bool,
    /// 放得下歌名
    pub title: bool,
}

/// 小視窗的封面和歌詞之間，收放按鈕放在這裡
const GAP: f32 = 28.0;
/// 小視窗收放封面的按鈕多厚
const FOLD: f32 = 16.0;
/// 比這個還矮的視窗放不下戰術介面的時間軸
pub const LOW: f32 = 70.0;
/// 浮動的工具列：圓角、離螢幕下緣多遠
pub const ROUND: f32 = 18.0;
const FLOAT: f32 = 22.0;

/// 這個大小的小視窗，字會放大幾倍
pub fn fit(w: f32, h: f32, layout: Layout) -> f32 {
    let vertical = layout == Layout::Mincho;
    let view = View {
        w,
        h,
        vertical,
        ..Default::default()
    };
    view.fit()
}

impl View {
    /// 只剩一兩行高，或直式的小視窗：滑鼠移上去才出現工具列
    pub fn bar_on_hover(&self) -> bool {
        if self.full || self.island {
            true
        } else if self.vertical {
            self.small()
        } else {
            self.h <= 100.0
        }
    }

    /// 封面放在歌詞的上方，而不是左邊
    pub fn above(&self) -> bool {
        self.w <= self.h
    }

    /// 封面展開時的範圍，不管現在有沒有展開；放不下時是 None
    pub fn panel(&self) -> Option<Rect> {
        let (w, h) = (self.w, self.h);
        if self.island {
            return None;
        }
        if self.full {
            return Some(match self.above() {
                true => Rect::new(w * 0.06, h * 0.05, w * 0.88, h * 0.36),
                false => Rect::new(w * 0.05, h * 0.08, w * 0.33, h * 0.84),
            });
        }
        let room = self.room();
        // 直式的工具列疊在歌詞上，封面要讓開
        let bar = if self.vertical && self.unlocked && !self.small() {
            76.0 + if self.tight() { 24.0 } else { 0.0 } // 窄的時候工具列會換行
        } else {
            0.0
        };
        let high = room.h - bar;
        // 歌詞優先，剩下的空間太小就不放
        if self.above() {
            let size = (high * 0.24).clamp(56.0, 120.0);
            (high - size - self.gap() >= 160.0).then(|| Rect::new(room.x, room.y, room.w, size))
        } else {
            let size = high.min(w * 0.33);
            let least = if self.vertical { 120.0 } else { 200.0 };
            (size >= 32.0 && room.w - size - self.gap() >= least)
                .then(|| Rect::new(room.x, room.y, size, high))
        }
    }

    /// 封面目前占的範圍；沒有展開時是 None
    pub fn side_panel(&self) -> Option<Rect> {
        self.panel().filter(|_| self.side)
    }

    /// 占滿螢幕時，字和封面要跟著螢幕變大
    pub fn grow(&self) -> f32 {
        if self.full {
            (self.w.min(self.h) / 480.0).max(1.0)
        } else {
            1.0
        }
    }

    /// 小視窗的字跟著視窗放大幾倍。預設的大小是 1；拉寬比拉高容易，
    /// 所以兩邊一起看，但不會大到一行放不下幾個字，或只剩一兩句
    pub fn fit(&self) -> f32 {
        if self.full || self.island {
            return 1.0;
        }
        // along 是一行的方向，across 是換句的方向
        let (along, across) = match self.vertical {
            true => (self.h / 760.0, self.w / 340.0),
            false => (self.w / 900.0, self.h / 300.0),
        };
        (along * across.max(1.0))
            .sqrt()
            .min(along * 1.6)
            .min((across * 1.2).max(1.0))
            .max(0.5)
    }

    /// 占滿螢幕時，工具列放大幾倍
    pub fn bar_grow(&self) -> f32 {
        match self.full {
            true => (self.w.min(self.h) / 800.0).clamp(1.0, 2.0),
            false => 1.0,
        }
    }

    /// 占滿螢幕時的字級
    pub fn full_size(&self) -> f32 {
        self.w.min(self.h) * if self.soft { 0.06 } else { 0.05 }
    }

    /// 封面和歌詞之間；戰術玻璃在目前這句的左邊有一條記號，要多留一點
    fn gap(&self) -> f32 {
        GAP + if self.soft { 14.0 } else { 0.0 }
    }

    fn small(&self) -> bool {
        self.w <= 240.0 || self.h <= 300.0
    }

    fn tight(&self) -> bool {
        !self.island && (self.w <= 480.0 || self.h <= 100.0)
    }

    pub fn radius(&self) -> f32 {
        if self.full {
            0.0
        } else if self.soft {
            // 很矮的視窗不能圓到吃掉內容
            (self.w.min(self.h) * 0.2).clamp(12.0, 26.0)
        } else if self.vertical {
            4.0
        } else {
            14.0
        }
    }

    /// 歌詞在邊緣淡出的寬度
    pub fn edge(&self) -> f32 {
        if self.full {
            self.w.min(self.h) * 0.08
        } else if !self.vertical && self.h <= 100.0 {
            6.0
        } else if self.small() {
            12.0
        } else {
            40.0
        }
    }

    fn inset(&self, top: f32, side: f32, bottom: f32) -> Rect {
        let (w, h) = (self.w - side * 2.0, self.h - top - bottom);
        Rect::new(side, top, w.max(1.0), h.max(1.0))
    }

    /// 歌詞的範圍，讓開封面
    pub fn stage(&self) -> Rect {
        let mut room = self.room();
        if let Some(panel) = self.side_panel() {
            let gap = if self.full { self.w * 0.06 } else { self.gap() };
            if self.above() {
                let top = panel.y + panel.h + gap;
                (room.h, room.y) = (room.y + room.h - top, top);
            } else {
                let left = panel.x + panel.w + gap;
                (room.w, room.x) = (room.x + room.w - left, left);
            }
        }
        room
    }

    /// 戰術介面：上緣放得下一排標籤
    pub fn headed(&self) -> bool {
        self.strips && !self.full && self.h >= 160.0 && !(self.vertical && self.small())
    }

    /// 上緣那排標籤到哪裡為止，照 tactical.rs 和 soft.rs 畫的大小
    fn header(&self) -> f32 {
        if self.soft {
            30.0
        } else {
            24.0
        }
    }

    /// 戰術介面：下緣的時間軸上面，還放得下時間和第幾句
    pub fn footed(&self) -> bool {
        self.headed() && !self.vertical && self.h >= 240.0 && self.w > 480.0
    }

    /// 沒有封面時歌詞的範圍
    fn room(&self) -> Rect {
        if self.full {
            return self.inset(self.h * 0.08, self.w * 0.06, self.h * 0.08);
        }
        if self.vertical {
            // 讓開上面那排標籤，和標籤下面指著目前這句的記號
            let top = match (self.headed(), self.unlocked) {
                // 收放封面的按鈕排在標籤下面
                (true, true) => self.header() + FOLD + 8.0,
                (true, _) => self.header() + 8.0,
                _ => 26.0,
            };
            return if self.small() {
                self.inset(10.0, 8.0, 10.0)
            } else {
                self.inset(top, 18.0, 20.0)
            };
        }
        let (edge, side) = if self.h <= 100.0 {
            (4.0, 12.0)
        } else if self.w <= 480.0 {
            (8.0, 12.0)
        } else {
            (12.0, 24.0)
        };
        let side = side + if self.soft { 6.0 } else { 0.0 };
        // 解鎖時讓出工具列的位置
        let bar = match (self.unlocked && !self.bar_on_hover(), self.tight()) {
            (false, _) => edge,
            (true, true) => 38.0,
            (true, false) => 50.0,
        };
        let top = match (self.headed(), self.soft) {
            (true, true) => 35.0,
            (true, _) => 27.0,
            _ => edge,
        };
        // 字不能碰到時間軸
        let foot = match self.strips && self.h >= LOW {
            // 戰術介面的時間和第幾句寫在時間軸的上面，戰術玻璃的和時間軸同一排
            true if self.footed() && !self.soft && self.unlocked => 32.0,
            true if self.footed() && !self.soft => 22.0,
            true if self.footed() => 18.0,
            true => 9.0,
            false => 0.0,
        };
        self.inset(top, side, bar + foot)
    }

    pub fn cover(&self) -> Rect {
        if self.vertical && self.unlocked && !self.small() && !self.full {
            self.inset(26.0, 18.0, 96.0)
        } else {
            self.stage()
        }
    }

    /// 提示文字要避開工具列
    pub fn status(&self) -> Rect {
        let mut r = self.stage();
        if self.vertical && self.unlocked && !self.small() && !self.full {
            r.h = (r.h - 70.0).max(1.0);
        }
        r
    }

    /// 封面邊長、和歌名的間隔、歌名字級；寬扁時歌名在旁邊，接近方形或直長時在下方
    pub fn credit(&self, panel: Option<Rect>) -> Credit {
        let (c, grow) = (panel.unwrap_or(self.cover()), self.grow());
        let gap = (c.h * 0.05).clamp(8.0, 22.0 * grow);
        if panel.is_some() {
            let below = self.full || !self.above();
            // 小視窗太矮時只放封面
            let title = self.full || self.above() || c.h >= 150.0;
            let art = match (below, title) {
                (true, true) => c.w.min(c.h * 0.66),
                _ => c.w.min(c.h),
            };
            let size = match (self.full, below) {
                (true, _) => (c.w.min(c.h) * 0.055).clamp(11.0, 24.0 * grow),
                (_, true) => (c.w * 0.09).clamp(11.0, 16.0),
                _ => (c.h * 0.17).clamp(11.0, 17.0),
            };
            return Credit {
                art,
                gap: if below { gap } else { 14.0 },
                size,
                below,
                title,
            };
        }
        if self.w / self.h <= 1.6 && self.h >= 150.0 {
            Credit {
                art: (c.h * 0.6).min(c.w * 0.78).min(240.0 * grow),
                gap,
                size: (c.w * 0.08).min(c.h * 0.09).clamp(11.0, 24.0 * grow),
                below: true,
                title: true,
            }
        } else {
            Credit {
                art: (c.h * 0.86).min(c.w * 0.34).min(220.0 * grow),
                gap,
                size: (c.h * 0.13).clamp(11.0, 26.0 * grow),
                below: false,
                title: true,
            }
        }
    }

    pub fn shows_artist(&self) -> bool {
        self.w > 320.0
    }

    pub fn toolbar(&self, values: &Values, measure: &dyn Fn(&str) -> f32) -> Toolbar {
        // 螢幕大時，當成小一點的螢幕排好，再整組放大
        let grow = self.bar_grow();
        let small = View {
            w: self.w / grow,
            h: self.h / grow,
            ..*self
        };
        let mut out = small.controls(values, measure);
        out.enlarge(grow);
        if let Some(rect) = self.fold_button() {
            let (open, above) = (self.side, self.above());
            out.buttons
                .push((Tool::Fold { open, above }, rect, String::new()));
        }
        out
    }

    /// 放不下時先收字和數字，再從不常用的按鈕開始拿掉
    fn controls(&self, values: &Values, measure: &dyn Fn(&str) -> f32) -> Toolbar {
        // 占滿螢幕時夠寬，直式也用橫的工具列
        let (w, v) = (self.w, self.vertical && !self.full);
        // 占滿螢幕和靈動島的工具列是一條和按鈕一樣寬的小條
        let float = self.full || self.island;
        let button = if self.tight() { 28.0 } else { 36.0 };
        let gap = match (v, w) {
            (false, _) if w <= 240.0 => 2.0,
            (true, _) => 4.0,
            _ if w <= 480.0 => 4.0,
            _ => 10.0,
        };
        let (left, right) = match (v, w) {
            _ if float => (10.0, 10.0),
            (true, _) => (12.0, 12.0),
            (_, w) if w <= 360.0 => (6.0, 22.0),
            (_, w) if w <= 480.0 => (10.0, 22.0),
            _ => (16.0, 30.0),
        };
        let title = match values.song.as_str() {
            "" => 0.0,
            song => (measure(song).ceil() + 4.0).min(w * 0.3) + 16.0,
        };
        let room = match (float, v) {
            (true, _) => w * 0.92 - left - right - title,
            // 歌名也要留一點位置
            (_, false) if w > 480.0 => w - left - right - 60.0,
            _ => w - left - right,
        };
        // 直式可以換行，但不能蓋住太多歌詞
        let most = match (v, self.small(), self.tight()) {
            (false, ..) => 1,
            (_, true, _) => (((self.h - 16.0) * 0.75 / (button + gap)) as usize).max(1),
            (_, _, true) => 2,
            _ => 1,
        };

        let mut groups = self.groups(values, measure, button, true);
        let rows = loop {
            let mut rows: Vec<(Vec<Group>, f32)> = Vec::new();
            for g in &groups {
                match rows.last_mut() {
                    Some((row, used)) if !v || *used + gap + g.width() <= room => {
                        *used += gap + g.width();
                        row.push(g.clone());
                    }
                    _ => rows.push((vec![g.clone()], g.width())),
                }
            }
            if rows.len() <= most && rows.iter().all(|r| r.1 <= room) {
                break rows;
            }
            let last = groups.iter().map(|g| g.rank).max().unwrap_or(0);
            if groups.iter().any(|g| g.wordy()) {
                groups = self.groups(values, measure, button, false);
            } else if last > 0 {
                groups.retain(|g| g.rank != last);
            } else {
                break rows;
            }
        };

        let mut out = Toolbar::default();
        let (above, below) = match (v, self.tight()) {
            _ if float => (7.0, 11.0), // 下面留給進度
            (true, _) => (6.0, 10.0),
            (_, true) => (5.0, 5.0),
            _ => (7.0, 7.0),
        };
        let song_row = v && !self.small();
        let lines = rows.len() as f32;
        let deep = lines * button + (lines - 1.0) * gap;
        let height = above + below + deep + if song_row { 32.0 + gap } else { 0.0 };
        out.rect = Rect::new(0.0, self.h - height, w, height);
        if float {
            let used = rows.first().map_or(0.0, |r| r.1);
            // 拉滑桿要夠長
            let least = if values.sizing { 300.0 } else { 0.0 };
            let wide = (left + title + used + right).max(least);
            let y = self.h - height - if self.full { FLOAT } else { 0.0 };
            out.rect = Rect::new((w - wide) / 2.0, y, wide, height);
        }
        let mut y = out.rect.y + above;
        if song_row {
            out.song = Some(Rect::new(left, y, w - left - right, 32.0));
            y += 32.0 + gap;
        }
        if values.sizing {
            let wide = (out.rect.w - left - right).min(560.0);
            let x = match float {
                true => out.rect.x + left,
                false => left + (w - left - right - wide) / 2.0,
            };
            out.slide(Rect::new(x, y, wide, deep), button, &values.size);
            return out;
        }
        let room = w - left - right;
        for (row, used) in rows {
            let spare = room - used;
            let mut x = left + (spare / 2.0).max(0.0);
            if float {
                x = out.rect.x + left;
                if title > 0.0 {
                    out.song = Some(Rect::new(x + 6.0, y, title - 16.0, button));
                }
                x += title;
            } else if !v && w > 480.0 {
                out.song = Some(Rect::new(left, y, (spare - gap).max(0.0), button));
                x = left + spare.max(0.0);
            }
            for g in row {
                for part in g.parts {
                    match part {
                        Part::Button(tool, w, text) => {
                            out.buttons.push((tool, Rect::new(x, y, w, button), text));
                            x += w;
                        }
                        Part::Value(text, w) => {
                            out.values.push((text, Rect::new(x, y, w, button)));
                            x += w;
                        }
                    }
                }
                x += gap;
            }
            y += button + gap;
        }
        out
    }

    /// 要放的按鈕，照出現的順序。words：旁邊有沒有寫字和數字
    fn groups(
        &self,
        values: &Values,
        measure: &dyn Fn(&str) -> f32,
        button: f32,
        words: bool,
    ) -> Vec<Group> {
        let (w, v) = (self.w, self.vertical && !self.full);
        let text = |on: bool, text: &str| match on && words {
            true => text.to_string(),
            false => String::new(),
        };
        let labelled = |tool, text: String| {
            let wide = match text.as_str() {
                "" => button,
                text => (button * 0.52 + 6.0 + measure(text).ceil() + 17.0).max(button),
            };
            vec![Part::Button(tool, wide, text)]
        };
        let single = |tool| labelled(tool, String::new());
        let has = |name: &str| self.full || values.tools.iter().any(|t| t == name);
        let mut groups = Vec::new();
        let mut add = |on: bool, rank: u8, parts: Vec<Part>| {
            if on {
                groups.push(Group { rank, parts });
            }
        };
        add(has("size"), 1, single(Tool::Size));
        let mut lead = single(Tool::Later);
        if words && w > if v { 320.0 } else { 360.0 } {
            let wide = (measure(&values.lead).ceil() + 6.0).max(56.0);
            lead.push(Part::Value(values.lead.clone(), wide));
        }
        lead.extend(single(Tool::Earlier));
        add(has("lead"), 2, lead);
        let font = text(w > 560.0, &values.font);
        add(!self.island && has("font"), 4, labelled(Tool::Font, font));
        let version = text(w > 360.0, &values.version);
        add(has("next"), 3, labelled(Tool::Next, version));
        add(has("settings"), 6, single(Tool::Settings));
        // 已經在靈動島上時，換成下面那個回去的
        add(!self.island && has("island"), 7, single(Tool::Island));
        add(!self.full && has("fullscreen"), 5, single(Tool::Fullscreen));
        // 這兩個是回去的路，不能拿掉
        add(self.full, 0, single(Tool::Exit));
        add(!self.full, 0, single(Tool::Lock));
        add(self.island, 0, single(Tool::Undock));
        groups
    }

    /// 收放封面的按鈕，放在封面和歌詞之間；收起時靠在邊緣
    fn fold_button(&self) -> Option<Rect> {
        let panel = self.panel()?;
        let above = self.above();
        let (thick, long, edge) = if self.full {
            (36.0, 72.0, 8.0)
        } else {
            // 直式的上緣是標籤，排在它下面
            let edge = match above && self.vertical && self.headed() {
                true => self.header(),
                false => 1.0,
            };
            (FOLD, 40.0, edge)
        };
        let room = self.room();
        // 小視窗的邊緣太窄時會蓋到歌詞，只能從設定收放
        let margin = match (above, self.vertical) {
            // 那裡是戰術介面的標籤
            (true, false) if self.headed() => 0.0,
            (true, _) => room.y,
            _ => room.x,
        };
        // 戰術玻璃在目前這句的左邊還有一條記號
        let mark = match self.soft && !above && !self.full {
            true => 10.0,
            false => 0.0,
        };
        if !self.unlocked || self.bar_on_hover() && !self.full || margin < edge + thick + mark {
            return None;
        }
        let near = |start: f32, length: f32| match (self.side, self.full) {
            (false, _) => edge,
            (true, true) => start + length + self.w * 0.025,
            (true, false) => start + length + (self.gap() - thick) / 2.0,
        };
        Some(if above {
            let y = near(panel.y, panel.h).min(self.stage().y - thick);
            Rect::new((self.w - long) / 2.0, y, long, thick)
        } else {
            let y = panel.y + (panel.h - long) / 2.0;
            Rect::new(near(panel.x, panel.w), y, thick, long)
        })
    }

    pub fn grip(&self) -> Rect {
        if self.full || self.island {
            return Rect::default();
        }
        Rect::new(self.w - 26.0, self.h - 26.0, 26.0, 26.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> Values {
        let all = ["size", "lead", "font", "next", "settings", "island"];
        Values {
            tools: all
                .iter()
                .chain(&["fullscreen"])
                .map(|t| t.to_string())
                .collect(),
            sizing: false,
            size: "300%".into(),
            lead: "提前 10.0s".into(),
            font: "黑體".into(),
            version: "8/8".into(),
            song: String::new(),
        }
    }
    fn measure(s: &str) -> f32 {
        s.chars()
            .map(|c| if c.is_ascii() { 7.5 } else { 13.0 })
            .sum()
    }

    #[test]
    fn buttons_never_overlap_or_leave_the_window_at_any_size() {
        for vertical in [false, true] {
            let (least_w, least_h) = if vertical { (96, 160) } else { (210, 44) };
            for w in least_w..1200 {
                let view = View {
                    w: w as f32,
                    h: least_h as f32 + 200.0,
                    vertical,
                    unlocked: true,
                    ..Default::default()
                };
                let bar = view.toolbar(&values(), &measure);
                let lock = bar.buttons.iter().find(|b| b.0 == Tool::Lock);
                assert!(lock.is_some(), "鎖定按鈕一定要在");
                for (i, (tool, r, _)) in bar.buttons.iter().enumerate() {
                    assert!(
                        r.x >= 0.0 && r.x + r.w <= view.w && r.y + r.h <= view.h,
                        "{w} {tool:?} {r:?}"
                    );
                    for (other, o, _) in &bar.buttons[..i] {
                        let apart = o.x + o.w <= r.x + 0.01
                            || r.x + r.w <= o.x + 0.01
                            || o.y + o.h <= r.y
                            || r.y + r.h <= o.y;
                        assert!(apart, "{w} {tool:?} {other:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn only_the_picked_buttons_are_shown() {
        let base = View {
            h: 200.0,
            unlocked: true,
            ..Default::default()
        };
        let tools = |view: View, picked: &[String]| -> Vec<Tool> {
            let values = Values {
                tools: picked.to_vec(),
                ..values()
            };
            let bar = view.toolbar(&values, &measure);
            let shown = bar.buttons.iter().map(|b| b.0);
            shown.filter(|t| !matches!(t, Tool::Fold { .. })).collect()
        };
        let usual = &crate::settings::Settings::default().tools;
        use Tool::*;
        // 預設的 6 個在最窄的小視窗也放得下
        for w in [210.0, 300.0, 370.0, 500.0, 900.0] {
            assert_eq!(
                tools(View { w, ..base }, usual),
                [Size, Next, Settings, Island, Fullscreen, Lock],
                "{w}"
            );
        }
        let island = View {
            w: 700.0,
            island: true,
            ..base
        };
        assert_eq!(
            tools(island, usual),
            [Size, Next, Settings, Fullscreen, Lock, Undock]
        );
        let tate = View {
            w: 300.0,
            h: 500.0,
            vertical: true,
            ..base
        };
        assert_eq!(
            tools(tate, usual),
            [Size, Next, Settings, Island, Fullscreen, Lock]
        );
        // 全部拿掉還是回得去、鎖得住
        assert_eq!(tools(View { w: 900.0, ..base }, &[]), [Lock]);
        assert_eq!(tools(island, &[]), [Lock, Undock]);
        let sizes = tools(View { w: 900.0, ..base }, &["size".into()]);
        assert_eq!(sizes, [Size, Lock]);
        // 占滿螢幕時不受影響
        let full = View {
            w: 1920.0,
            h: 1080.0,
            full: true,
            ..base
        };
        assert_eq!(tools(full, &[]), tools(full, usual));
        assert!(tools(full, &[]).contains(&Size));
    }

    #[test]
    fn the_size_slider_covers_the_buttons_on_every_screen() {
        let bars = |view: View| {
            let bar = |sizing| {
                let values = Values { sizing, ..values() };
                view.toolbar(&values, &measure)
            };
            (bar(false), bar(true))
        };
        let views = (96..2000).step_by(7).flat_map(|w| {
            let view = |vertical, full, island, h| View {
                w: w as f32,
                h,
                vertical,
                full,
                island,
                unlocked: true,
                ..Default::default()
            };
            [
                (w >= 210).then_some(view(false, false, false, 44.0)),
                (w >= 210).then_some(view(false, false, false, 300.0)),
                Some(view(true, false, false, 160.0)),
                Some(view(true, false, false, 700.0)),
                (w >= 800).then_some(view(false, true, false, 1080.0)),
                (w >= 420).then_some(view(false, false, true, 200.0)),
            ]
        });
        for view in views.flatten() {
            let (usual, sizing) = bars(view);
            let line = sizing.slider.unwrap();
            assert!(
                usual.slider.is_none() && line.w >= 60.0,
                "{view:?} {line:?}"
            );
            // 高度不變，歌詞才不會跳
            assert!((usual.rect.h - sizing.rect.h).abs() < 0.01, "{view:?}");
            let r = sizing.rect;
            assert!(line.x >= r.x && line.x + line.w <= r.x + r.w + 0.01);
            assert!(line.y >= r.y && line.y + line.h <= r.y + r.h);
            assert!(r.x >= -0.01 && r.x + r.w <= view.w + 0.01, "{view:?} {r:?}");
            for (tool, r, _) in &sizing.buttons {
                assert!(matches!(tool, Tool::Size | Tool::Fold { .. }), "{tool:?}");
                assert!(apart(r, &line));
            }
            assert!(sizing.values.iter().all(|v| apart(&v.1, &line)));
        }
    }

    #[test]
    fn text_follows_the_window_but_keeps_its_default_size() {
        let wide = |w, h| fit(w, h, Layout::Classic);
        assert_eq!(wide(900.0, 300.0), 1.0);
        assert_eq!(fit(340.0, 760.0, Layout::Mincho), 1.0);
        assert!(wide(1800.0, 600.0) > 1.8 && wide(450.0, 150.0) < 0.75);
        // 只拉寬或只拉高時變得比較少，矮的視窗也不會被字塞滿
        assert!(wide(1800.0, 300.0) <= 1.2 && wide(900.0, 600.0) <= 1.5);
        let mut last = wide(210.0, 300.0);
        for w in (210..2600).step_by(10) {
            let now = wide(w as f32, 300.0);
            assert!(now >= last && now - last < 0.05, "{w} 要平順地變大");
            last = now;
        }
    }

    fn apart(a: &Rect, b: &Rect) -> bool {
        a.x + a.w <= b.x + 0.01
            || b.x + b.w <= a.x + 0.01
            || a.y + a.h <= b.y + 0.01
            || b.y + b.h <= a.y + 0.01
    }

    #[test]
    fn a_cover_in_a_small_window_never_squeezes_out_the_lyrics() {
        let mut shown = [0; 2];
        for (w, h) in (96..1300)
            .step_by(17)
            .flat_map(|w| (44..1000).step_by(13).map(move |h| (w as f32, h as f32)))
        {
            for (vertical, unlocked) in [(false, false), (false, true), (true, false), (true, true)]
            {
                let folded = View {
                    w,
                    h,
                    vertical,
                    unlocked,
                    ..Default::default()
                };
                let open = View {
                    side: true,
                    ..folded
                };
                let (stage, bar) = (open.stage(), open.toolbar(&values(), &measure));
                let Some(panel) = open.side_panel() else {
                    assert_eq!(stage, folded.stage(), "放不下時和沒有封面一樣");
                    continue;
                };
                shown[vertical as usize] += 1;
                assert!(apart(&panel, &stage), "{open:?}");
                assert!(!unlocked || open.bar_on_hover() || apart(&panel, &bar.rect));
                let least = if vertical { 120.0 } else { 200.0 };
                if open.above() {
                    assert!(stage.h >= 160.0, "{open:?} {stage:?}");
                } else {
                    assert!(stage.w >= least, "{open:?} {stage:?}");
                }
                let plan = open.credit(Some(panel));
                assert!(plan.art <= panel.w + 0.01 && plan.art <= panel.h + 0.01);
                for view in [open, folded] {
                    let bar = view.toolbar(&values(), &measure);
                    let is_fold = |b: &&(Tool, Rect, String)| matches!(b.0, Tool::Fold { .. });
                    if let Some((_, r, _)) = bar.buttons.iter().find(is_fold) {
                        assert!(apart(r, &view.stage()), "{view:?} {r:?}");
                        assert!(apart(r, &bar.rect), "{view:?} {r:?}");
                        assert!(!view.side || apart(r, &panel), "{view:?} {r:?}");
                    }
                }
            }
        }
        assert!(shown[0] > 500 && shown[1] > 500, "{shown:?}");
    }

    #[test]
    fn labels_never_touch_the_lyrics_or_the_cover_button() {
        let (mut folds, mut feet) = (0, 0);
        for (w, h) in (250..1300)
            .step_by(15)
            .flat_map(|w| (160..1000).step_by(20).map(move |h| (w as f32, h as f32)))
        {
            for i in 0..8 {
                let view = View {
                    w,
                    h,
                    vertical: i & 1 > 0,
                    unlocked: i & 2 > 0,
                    soft: i & 4 > 0,
                    strips: true,
                    ..Default::default()
                };
                let (stage, bar) = (view.stage(), view.toolbar(&values(), &measure));
                if view.headed() {
                    assert!(stage.y >= view.header(), "{view:?}");
                    if let Some(rect) = view.fold_button().filter(|_| view.above()) {
                        folds += 1;
                        assert!(rect.y >= view.header() && rect.y + rect.h <= stage.y);
                    }
                }
                if view.footed() {
                    feet += 1;
                    let floor = if view.unlocked { bar.rect.y } else { h };
                    let high = if view.soft { 16.0 } else { 31.0 };
                    let end = stage.y + stage.h;
                    assert!(end <= floor - high, "{view:?} {end} {floor}");
                }
            }
        }
        assert!(folds > 100 && feet > 100);
    }

    #[test]
    fn lyrics_keep_a_usable_area_in_the_smallest_windows() {
        for (w, h, vertical) in [(210.0, 44.0, false), (96.0, 160.0, true)] {
            let stage = View {
                w,
                h,
                vertical,
                unlocked: true,
                ..Default::default()
            }
            .stage();
            assert!(stage.w >= 80.0 && stage.h >= 36.0, "{stage:?}");
        }
    }

    #[test]
    fn title_moves_below_the_cover_only_when_there_is_no_room_beside_it() {
        let stacked = |w, h| {
            View {
                w,
                h,
                vertical: false,
                unlocked: false,
                ..Default::default()
            }
            .credit(None)
            .below
        };
        assert!(!stacked(900.0, 300.0));
        assert!(stacked(400.0, 400.0));
        assert!(!stacked(150.0, 120.0)); // 太矮時上下放不下
    }

    #[test]
    fn fullscreen_parts_stay_apart_on_every_monitor() {
        let monitors = [
            (1920.0, 1080.0),
            (3840.0, 2160.0),
            (1280.0, 720.0),
            (1080.0, 1920.0),
        ];
        for (w, h) in monitors {
            for (vertical, side) in [(false, true), (false, false), (true, true), (true, false)] {
                let view = View {
                    w,
                    h,
                    vertical,
                    unlocked: true,
                    full: true,
                    side,
                    island: false,
                    strips: true,
                    soft: false,
                };
                let stage = view.stage();
                assert!(stage.x >= 0.0 && stage.x + stage.w <= w && stage.h <= h);
                assert!(stage.w > w * 0.45, "{w} {h} {stage:?}");
                let mut values = values();
                if !side {
                    values.song = "一首名字特別長的歌，長到工具列放不下".repeat(3);
                }
                let bar = view.toolbar(&values, &measure);
                // 浮在正中間，上下左右都碰不到螢幕的邊緣
                let r = bar.rect;
                assert!(r.w < w * 0.95 && r.y + r.h < h - 10.0, "{r:?}");
                assert!((r.x + r.w / 2.0 - w / 2.0).abs() < 0.01);
                if let Some(song) = bar.song {
                    let first = bar.buttons[0].1;
                    assert!(song.x > r.x && song.x + song.w < first.x);
                }
                let has = |tool| bar.buttons.iter().any(|b| b.0 == tool);
                assert!(has(Tool::Exit) && !has(Tool::Lock));
                // 不管歌詞的方向和螢幕的形狀，都可以放封面
                let above = w < h;
                assert!(has(Tool::Fold { open: side, above }));
                assert_eq!(view.side_panel().is_some(), side);
                if let Some(panel) = view.side_panel() {
                    assert!(apart(&panel, &stage));
                }
                for (i, (tool, r, _)) in bar.buttons.iter().enumerate() {
                    assert!(r.x >= 0.0 && r.x + r.w <= w && r.y + r.h <= h, "{tool:?}");
                    if matches!(tool, Tool::Fold { .. }) {
                        assert!(apart(r, &stage), "收放按鈕不能蓋到歌詞 {r:?} {stage:?}");
                    }
                    for (other, o, _) in &bar.buttons[..i] {
                        assert!(apart(r, o), "{w} {tool:?} {other:?}");
                    }
                }
            }
        }
    }
}
