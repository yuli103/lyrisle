//! 設定的內容與存檔。

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

/// 小視窗和靈動島預設的字級
pub const FONT: u32 = 32;
pub const ISLAND: u32 = 20;
pub const MIN_FONT: u32 = 10;
pub const MAX_FONT: u32 = 96;
pub const MAX_LEAD: f64 = 10.0;
/// 全螢幕字級的比例，單位是 %
pub const MIN_ZOOM: u32 = 50;
pub const MAX_ZOOM: u32 = 200;
/// 靈動島的字級
pub const MIN_ISLAND: u32 = 12;
pub const MAX_ISLAND: u32 = 36;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Mincho,
    Classic,
}

/// 歌詞現在用哪一種樣子出現
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Window,
    /// 固定在螢幕正上方的靈動島
    Island,
    Full,
}

/// 視窗位置與大小，單位是實體像素
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// 介面的語言：zh、en、ja，或 auto 照 Windows 的
    pub language: String,
    /// 目前的版面，由 direction 和歌詞的語言決定；存起來是為了下次開啟時沿用
    pub layout: Layout,
    /// 使用者選的方向：auto 依歌詞的語言，或固定 vertical、horizontal
    pub direction: String,
    pub font: String,
    /// 小視窗的字級：視窗是預設大小時的 px，放大縮小視窗時跟著變
    pub font_size: u32,
    /// font_size 已經是上面說的意思。2.3.0 以前固定大小，第一次開啟時換算
    pub scaled: bool,
    /// 所有歌的歌詞都提前幾秒，負數是延後；每首歌另外調的存在 leads.json
    pub lead: f64,
    /// 色碼，或 cover（從封面取色）
    pub color: String,
    /// 顏色是自己調的，設定裡要顯示滑桿
    pub custom_color: bool,
    /// 鎖定時的背景深淺；解鎖時固定有底色，才好拖曳和點按鈕
    pub locked_backdrop: f64,
    pub karaoke: String,
    /// 歌詞的質感：plain 或 glass（折射玻璃，截圖拍不到）
    pub material: String,
    pub locked: bool,
    /// 最多同時顯示幾句，0 代表不限制
    pub max_lines: usize,
    /// 換到下一句的動畫：scroll 一起捲動，follow 逐句跟上
    pub motion: String,
    /// 其他程式全螢幕時：show 照常顯示，hide 自動隱藏
    pub other_fullscreen: String,
    /// 歌詞占滿螢幕；重開程式一律從小視窗開始，所以不存
    #[serde(skip)]
    pub fullscreen: bool,
    /// 全螢幕時的字級依螢幕大小決定，再乘上這個比例（%）
    pub full_zoom: u32,
    /// 全螢幕時旁邊放封面
    pub side_cover: bool,
    /// 小視窗一直放著封面
    pub window_cover: bool,
    /// 固定在螢幕正上方，只顯示目前這句。全螢幕時也記著，離開後回到這裡
    pub island: bool,
    pub island_size: u32,
    /// 底色：black、clear 半透明、cover 封面、none
    pub island_style: String,
    /// 形狀：pill 膠囊、round 圓角、notch 貼齊螢幕上緣
    pub island_shape: String,
    /// 往上隱藏：never、idle 沒有歌詞時、always 滑鼠碰到上緣才出現
    pub island_hide: String,
    /// 歌詞畫面用戰術介面：編號、角框、斜紋和時間軸
    pub tactical: bool,
    /// 戰術介面換成戰術玻璃：圓角、玻璃和一個黃色重點。舊版不認得這一項，會當成戰術介面
    pub soft: bool,
    /// 設定、選單、更新和安裝的畫面：tactical、soft（戰術玻璃）或 glass（液態玻璃）；安裝程式也會讀
    pub panels: String,
    /// 改過的快捷鍵，沒改的不記；空字串是關掉。預設的在 hotkeys.rs
    pub hotkeys: BTreeMap<String, String>,
    /// 小視窗和靈動島上要放哪些按鈕，名稱在 preferences.rs 的 TOOLS。鎖定一定有
    pub tools: Vec<String>,
    /// 永遠在其他視窗的上面
    pub always_on_top: bool,
    /// 歌詞旁邊的小字：中文翻譯、羅馬拼音
    pub translation: bool,
    pub roman: bool,
    /// 上次執行的版本，用來判斷是不是剛更新完；1.3.0 以前沒有記，會是空的
    pub last_version: String,
    /// 使用者選擇略過的新版本
    pub skipped_version: String,
    /// 兩種版面的視窗形狀差很多，分開記
    pub mincho_window: Option<Bounds>,
    pub classic_window: Option<Bounds>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            layout: Layout::Mincho,
            direction: "auto".into(),
            font: "auto".into(),
            font_size: FONT,
            scaled: false,
            lead: 0.0,
            color: "#ffffff".into(),
            custom_color: false,
            locked_backdrop: 0.0,
            karaoke: "all".into(),
            material: "plain".into(),
            locked: false,
            max_lines: 5,
            motion: "scroll".into(),
            other_fullscreen: "show".into(),
            fullscreen: false,
            full_zoom: 100,
            side_cover: true,
            window_cover: false,
            island: false,
            island_size: ISLAND,
            island_style: "black".into(),
            island_shape: "pill".into(),
            island_hide: "idle".into(),
            tactical: true,
            soft: false,
            panels: "tactical".into(),
            hotkeys: BTreeMap::new(),
            tools: ["size", "next", "settings", "island", "fullscreen"]
                .map(String::from)
                .into(),
            always_on_top: true,
            translation: true,
            roman: false,
            last_version: String::new(),
            skipped_version: String::new(),
            mincho_window: None,
            classic_window: None,
        }
    }
}

impl Settings {
    pub fn load(file: &Path) -> Option<Self> {
        let text = fs::read_to_string(file).ok()?;
        serde_json::from_str::<Self>(&text).ok().map(Self::sane)
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        write_atomic(file, &serde_json::to_string_pretty(self)?)
    }

    /// 檔案可能被手動改過，把數值收回合理範圍
    fn sane(mut self) -> Self {
        self.font_size = self.font_size.clamp(MIN_FONT, MAX_FONT);
        self.full_zoom = self.full_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.island_size = self.island_size.clamp(MIN_ISLAND, MAX_ISLAND);
        self.lead = clamp_lead(self.lead);
        self.locked_backdrop = self.locked_backdrop.clamp(0.0, 1.0);
        self
    }

    /// 歌詞實際用的字體：沒有特別選時，戰術介面有自己的
    pub fn face_name(&self) -> &str {
        match self.font.as_str() {
            "auto" if self.tactical => "tactical",
            font => font,
        }
    }

    /// 歌詞畫面是戰術玻璃
    pub fn soft(&self) -> bool {
        self.tactical && self.soft
    }

    /// 歌詞的風格：tactical、soft（戰術玻璃）或 glass（液態玻璃，沒有裝飾）
    pub fn style(&self) -> &'static str {
        match (self.tactical, self.soft) {
            (false, _) => "glass",
            (_, true) => "soft",
            _ => "tactical",
        }
    }

    pub fn mode(&self) -> Mode {
        match (self.fullscreen, self.island) {
            (true, _) => Mode::Full,
            (_, true) => Mode::Island,
            _ => Mode::Window,
        }
    }

    /// 靈動島一律橫式
    pub fn vertical(&self) -> bool {
        self.layout == Layout::Mincho && self.mode() != Mode::Island
    }

    /// 目前的模式要不要一直放著封面
    pub fn cover_open(&self) -> bool {
        match self.fullscreen {
            true => self.side_cover,
            false => self.window_cover,
        }
    }

    /// 目前的模式的字級
    pub fn size(&self) -> u32 {
        match self.mode() {
            Mode::Window => self.font_size,
            Mode::Full => self.full_zoom,
            Mode::Island => self.island_size,
        }
    }

    /// 改目前的模式的字級，另外兩種不變
    pub fn set_size(&mut self, size: u32) {
        let (least, most, _) = self.sizes();
        let size = size.clamp(least, most);
        match self.mode() {
            Mode::Window => self.font_size = size,
            Mode::Full => self.full_zoom = size,
            Mode::Island => self.island_size = size,
        }
    }

    /// 目前的模式的字級最小、最大，以及預設是多少
    pub fn sizes(&self) -> (u32, u32, u32) {
        match self.mode() {
            Mode::Window => (MIN_FONT, MAX_FONT, FONT),
            Mode::Full => (MIN_ZOOM, MAX_ZOOM, 100),
            Mode::Island => (MIN_ISLAND, MAX_ISLAND, ISLAND),
        }
    }

    /// 更新前的字級是固定的 px，換算成跟著視窗大小變的；fit 是現在的視窗會放大幾倍。
    /// 看起來的大小不變
    pub fn upgrade(&mut self, fit: f32) {
        if std::mem::replace(&mut self.scaled, true) {
            return;
        }
        let size = (self.font_size as f32 / fit.max(0.1)).round() as u32;
        self.font_size = size.clamp(MIN_FONT, MAX_FONT);
        // 以前調字級的滑桿在設定裡，搬到這個按鈕上
        if !self.tools.iter().any(|t| t == "size") {
            self.tools.insert(0, "size".into());
        }
    }

    pub fn bounds(&self) -> Option<Bounds> {
        match self.layout {
            Layout::Mincho => self.mincho_window,
            Layout::Classic => self.classic_window,
        }
    }

    pub fn set_bounds(&mut self, bounds: Bounds) {
        // 占滿螢幕和靈動島的大小不能記成小視窗的
        if self.mode() != Mode::Window {
            return;
        }
        match self.layout {
            Layout::Mincho => self.mincho_window = Some(bounds),
            Layout::Classic => self.classic_window = Some(bounds),
        }
    }
}

/// 收在正負 10 秒內，並去掉 0.1 累加出來的浮點誤差
pub fn clamp_lead(lead: f64) -> f64 {
    let rounded = (lead * 10.0).round() / 10.0;
    // 加 0.0 是為了把 -0.0 變成 0.0
    rounded.clamp(-MAX_LEAD, MAX_LEAD) + 0.0
}

/// 先寫暫存檔再改名，寫到一半當機也不會弄壞原本的檔案
pub fn write_atomic(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = file.with_extension("tmp");
    fs::write(&temp, text)?;
    fs::rename(temp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_old_electron_settings() {
        // 舊版多出來的欄位要能略過
        let old = r##"{"layout":"classic","fontSize":40,"lead":0.3,"color":"#ffe08a","backdrop":0.35,
            "lockedBackdrop":0.6,"karaoke":"exact","locked":true,"bounds":{"x":1,"y":2,"width":3,"height":4},"minchoBounds":null}"##;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(
            (s.layout, s.font_size, s.locked),
            (Layout::Classic, 40, true)
        );
        assert_eq!((s.lead, s.karaoke.as_str()), (0.3, "exact"));
        assert_eq!(s.classic_window, None);
        // 更新後，原本的使用習慣不能變
        assert!(s.always_on_top && !s.window_cover && s.direction == "auto");
    }

    #[test]
    fn older_choices_keep_their_look() {
        let read = |text: &str| -> Settings { serde_json::from_str(text).unwrap() };
        assert_eq!(read("{}").style(), "tactical");
        assert_eq!(read(r#"{"tactical":true}"#).style(), "tactical");
        assert_eq!(read(r#"{"tactical":false}"#).style(), "glass");
        let soft = read(r#"{"tactical":true,"soft":true}"#);
        assert!(soft.soft() && soft.face_name() == "tactical");
    }

    #[test]
    fn repairs_out_of_range_values() {
        let s: Settings =
            serde_json::from_str(r#"{"fontSize":9999,"lead":-50,"lockedBackdrop":7}"#).unwrap();
        let s = s.sane();
        assert_eq!(
            (s.font_size, s.lead, s.locked_backdrop),
            (MAX_FONT, -MAX_LEAD, 1.0)
        );
    }

    #[test]
    fn older_text_sizes_look_the_same_after_updating() {
        let mut s: Settings =
            serde_json::from_str(r#"{"fontSize":40,"tools":["next","lead"]}"#).unwrap();
        s.upgrade(1.25);
        assert_eq!((s.font_size, s.scaled), (32, true));
        assert_eq!(s.tools, ["size", "next", "lead"]);
        // 只換算一次；之後把按鈕拿掉也不會又跑回來
        s.tools.clear();
        s.upgrade(2.0);
        assert!(s.font_size == 32 && s.tools.is_empty());
    }

    #[test]
    fn each_mode_keeps_its_own_text_size() {
        let mut s = Settings::default();
        s.set_size(48);
        s.island = true;
        s.set_size(999);
        s.fullscreen = true;
        s.set_size(0);
        assert_eq!(
            (s.font_size, s.island_size, s.full_zoom),
            (48, MAX_ISLAND, MIN_ZOOM)
        );
        assert_eq!(s.size(), MIN_ZOOM);
    }

    #[test]
    fn lead_has_no_float_residue() {
        let mut lead = 0.0;
        for _ in 0..3 {
            lead = clamp_lead(lead + 0.1);
        }
        assert_eq!(lead, 0.3);
        for _ in 0..3 {
            lead = clamp_lead(lead - 0.1);
        }
        assert!(lead == 0.0 && lead.is_sign_positive());
    }

    #[test]
    fn fullscreen_never_overwrites_the_small_window() {
        let b = |width| Bounds {
            x: 0,
            y: 0,
            width,
            height: 300,
        };
        let mut s = Settings::default();
        s.set_bounds(b(400));
        s.fullscreen = true;
        s.set_bounds(b(1920));
        s.layout = Layout::Classic; // 全螢幕時換到另一種版面的歌
        s.set_bounds(b(1920));
        assert_eq!((s.mincho_window, s.classic_window), (Some(b(400)), None));
        // 關掉再開不會停在全螢幕
        let text = serde_json::to_string(&s).unwrap();
        let again: Settings = serde_json::from_str(&text).unwrap();
        assert!(!again.fullscreen);
        // 離開全螢幕後回到靈動島，它的大小也不能記成小視窗的
        s.island = true;
        assert_eq!(s.mode(), Mode::Full);
        s.fullscreen = false;
        s.set_bounds(b(760));
        assert_eq!((s.mode(), s.classic_window), (Mode::Island, None));
    }

    #[test]
    fn each_layout_keeps_its_own_bounds() {
        let b = |x| Bounds {
            x,
            y: 0,
            width: 10,
            height: 10,
        };
        let mut s = Settings::default();
        s.set_bounds(b(1));
        s.layout = Layout::Classic;
        assert_eq!(s.bounds(), None);
        s.set_bounds(b(2));
        assert_eq!(
            (s.mincho_window, s.classic_window),
            (Some(b(1)), Some(b(2)))
        );
    }
}
