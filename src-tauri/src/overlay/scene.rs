//! 畫面現在該長什麼樣子：把播放進度、歌詞、設定與滑鼠位置變成一張 Picture。
//! 不碰視窗與網路。時間單位是秒（Unix 時間）。

use super::{
    geometry::{Tool, Toolbar, Values, View, ROUND},
    island::Island,
    morph::frost,
    stage::{progress, Extent, Plan, Row, Stage},
    tactical::{self, Tactical, Target},
    unlock::Unlock,
};
use crate::{
    render::{
        fonts::{face, Face},
        glass::Paint,
        lang::{self, tr, Lang},
        painter::{label_style, Art, Bar, Button, Label, Picture, Place, Rect, Sheet, Text},
        text::{widen, Rasterizer, Style},
        tween::Tween,
    },
    settings::{self, Mode, Settings},
};
use lyrics::{
    session::{Lyrics, Status},
    timing::{is_japanese, Timing},
    tracker::Tracker,
};

/// 前奏比這個短就不顯示封面，免得一閃而過
const COVER_MIN: f64 = 3.0;
/// 開始唱之前多久淡出
const COVER_OUT: f64 = 1.2;
/// 按住按鈕多久開始連續調整，以及之後的間隔
const HOLD: f64 = 0.42;
const REPEAT: f64 = 0.09;
/// 更新後的招呼：逐字亮起、停留，然後淡出接回歌詞
const GREET: f64 = 3.6;
/// 滑鼠離開多久，就把調字級的滑桿收起來
const AWAY: f64 = 3.0;
/// 占滿螢幕時，滑鼠停多久就把工具列和游標收起來
const IDLE: f64 = 3.0;
/// 換歌後等新封面多久，才把上一張收掉；封面通常比歌名晚一點到
const COVER_WAIT: f64 = 1.8;
/// 逐字前緣的水波起伏幾個字
const WAVE: f32 = 0.2;
/// 收放封面的動畫多長
const FOLD: f64 = 0.4;
/// 翻譯和讀音的字級，以及和歌詞的距離，都以歌詞的字級為單位
pub(super) const NOTE: f32 = 0.62;
/// 小字再小也要看得清楚，單位是縮放前的 px
pub(super) const LEAST: f32 = 11.0;
const NOTE_GAP: f32 = 0.08;
pub struct Scene {
    pub settings: Settings,
    /// 這首歌另外提前幾秒，加在設定的上面
    pub song_lead: f64,
    pub tracker: Tracker,
    pub(super) lyrics: Lyrics,
    pub(super) face: Face,
    pub stage: Stage,
    /// 目前封面的歌名和歌手
    pub cover: Option<(String, String)>,
    /// 從封面挑出來的顏色
    pub accent: [f32; 3],
    /// 歌詞的顏色，換歌時慢慢變
    pub(super) ink: [Tween; 3],
    /// 滑鼠在視窗裡的位置
    pub pointer: Option<(f32, f32)>,
    /// 滑鼠上次移動的時間
    pub(super) pointed: f64,
    pub(super) unlock: Unlock,
    pub(super) pressed: Option<(Tool, f64)>,
    /// 其他程式全螢幕，靈動島讓滑鼠穿過去，免得點到後遊戲跳出全螢幕
    pub yielding: bool,
    /// 正在調字級，工具列換成滑桿
    pub(super) sizing: bool,
    pub toolbar: Toolbar,
    /// 上次排版時的條件，變了才重排
    pub(super) arranged: Option<Arranged>,
    pub(super) view: View,
    pub(super) scale: f32,
    pub(super) panel: Tween,
    corners: Tween,
    inset: Tween,
    bar: Tween,
    covered: Tween,
    zoom: Tween,
    /// 鎖定又沒有東西可顯示時整個淡出
    quiet: Tween,
    quiet_since: Option<f64>,
    /// 出現在螢幕上的程度，顯示和隱藏時用
    pub presence: Tween,
    /// 換樣子的途中先不畫工具列和角框，到了才進來
    pub arriving: Tween,
    /// 正在換樣子
    pub leaping: bool,
    /// 剛換樣子，歌詞直接到位，不用再進場
    settled: bool,
    /// 上一張畫面的歌詞，換歌時讓它們離開；以及離開的歌詞和開始的時間
    words: Vec<Text>,
    ghosts: Vec<Text>,
    came: Tween,
    entering: bool,
    /// 封面旁邊的歌名換了多少，以及上一首的
    titled: Tween,
    title: (String, Vec<Text>),
    old_title: Vec<Text>,
    /// 換封面時前一張還剩多少
    pub(super) turned: Tween,
    /// 工具列按鈕變動之前的樣子
    was: Toolbar,
    regrouped: Tween,
    /// 每個按鈕亮起、按下的程度
    lights: Vec<(Tool, Tween, Tween)>,
    pub(super) island: Island,
    pub(super) tactical: Tactical,
    /// 招呼的內容和開始的時間
    greeting: Option<(String, f64)>,
    greeted: Tween,
    /// 旁邊的封面展開了多少
    fold: Tween,
    /// 收放封面時，歌詞的範圍從 leaving 慢慢變到現在的
    leaving: Rect,
    glide: Tween,
    /// 封面的圖已經有了
    pictured: Tween,
    /// 從什麼時候開始手上的封面不是這首歌的
    outdated: Option<f64>,
    /// 占滿螢幕時，封面做成的背景
    pub(super) backdrop: Tween,
    /// 戰術玻璃後面的畫面準備好了，慢慢從一般的底色換過去
    pub(super) frosted: Tween,
    /// 玻璃染上封面顏色的程度
    pub(super) tinted: Tween,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Arranged {
    view: View,
    scale: f32,
    font: String,
    /// 工具列的字跟著視窗的樣子換
    look: crate::render::tactical::Skin,
    size: f32,
    lead: f64,
    most: usize,
    /// 要不要顯示翻譯、讀音
    notes: (bool, bool),
    values: Values,
}

pub fn message(status: Status) -> &'static str {
    match status {
        Status::Idle => tr([
            "用 Spotify 或 YouTube Music 播歌，歌詞就會出現在這裡",
            "Play a song on Spotify or YouTube Music to see its lyrics",
            "Spotify か YouTube Music で曲を再生すると、ここに歌詞が表示されます",
        ]),
        Status::Loading => tr([
            "搜尋歌詞中…",
            "Looking for lyrics…",
            "歌詞を検索しています…",
        ]),
        Status::Missing => tr([
            "找不到同步歌詞，可以從系統匣的「換歌詞」搜尋",
            "No synced lyrics found. Try Change lyrics in the tray menu",
            "同期歌詞が見つかりません。通知領域の「歌詞を変更」から探せます",
        ]),
        Status::Instrumental => tr(["♪ 純音樂", "♪ Instrumental", "♪ インストゥルメンタル"]),
        Status::Unsure => tr([
            "沒有把握是同一首歌，按「換歌詞」自己挑",
            "Not sure these match. Use Change lyrics to pick",
            "同じ曲か確認できません。「歌詞を変更」で選んでください",
        ]),
        Status::Hidden => tr([
            "這首歌已設為不顯示歌詞",
            "Lyrics are turned off for this song",
            "この曲は歌詞を表示しない設定です",
        ]),
        Status::Error => tr([
            "連不上歌詞服務，稍後自動重試",
            "Cannot reach the lyrics service. Trying again soon",
            "歌詞サービスに接続できません。あとで自動的に再試行します",
        ]),
        Status::Ok => "",
    }
}

pub fn rgb(hex: &str) -> [f32; 3] {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xffffff);
    [16, 8, 0].map(|shift| (value >> shift & 255) as f32 / 255.0)
}

/// 水面起伏幾個字；開頭和結尾要平，沒唱的字才不會先亮、唱完也不會缺一塊。
/// 跟著歌曲的進度流動，暫停時就靜止；兩個波都剛好轉整數圈時歸零，數字才不會越來越大
pub(super) fn ripple(sung: f32, full: f32, focus: f32, t: f64) -> [f32; 2] {
    let calm = |chars: f32| (chars / 0.6).clamp(0.0, 1.0);
    let rise = WAVE * focus * calm(sung) * calm(full - 1.0 - sung);
    if rise > 0.0 {
        [
            (t * 3.4).rem_euclid(std::f64::consts::TAU * 2.0) as f32,
            rise,
        ]
    } else {
        [0.0; 2]
    }
}

impl Scene {
    pub fn new(settings: Settings) -> Self {
        let target = |on: bool, value: f32| Tween::at(if on { value } else { 0.0 });
        let unlocked = !settings.locked;
        Self {
            panel: Tween::at(if unlocked {
                0.78
            } else {
                settings.locked_backdrop as f32
            }),
            corners: target(unlocked, 0.7),
            inset: Tween::at(if unlocked { 4.0 } else { 14.0 }),
            bar: Tween::default(),
            covered: Tween::default(),
            zoom: Tween::at(0.94),
            quiet: Tween::at(1.0),
            quiet_since: None,
            presence: Tween::at(1.0),
            arriving: Tween::at(1.0),
            leaping: false,
            settled: true,
            words: Vec::new(),
            ghosts: Vec::new(),
            came: Tween::at(1.0),
            entering: false,
            titled: Tween::at(1.0),
            title: Default::default(),
            old_title: Vec::new(),
            turned: Tween::default(),
            was: Toolbar::default(),
            regrouped: Tween::at(1.0),
            lights: Vec::new(),
            island: Island::default(),
            tactical: Tactical::default(),
            greeting: None,
            greeted: Tween::default(),
            fold: Tween::default(),
            leaving: Rect::default(),
            glide: Tween::at(1.0),
            pictured: Tween::default(),
            outdated: None,
            backdrop: Tween::default(),
            frosted: Tween::default(),
            tinted: Tween::default(),
            song_lead: 0.0,
            tracker: Tracker::default(),
            lyrics: Lyrics::default(),
            face: face(settings.face_name(), settings.vertical()),
            stage: Stage::default(),
            cover: None,
            accent: [1.0; 3],
            ink: rgb(&settings.color).map(Tween::at),
            pointer: None,
            pointed: 0.0,
            unlock: Unlock::default(),
            pressed: None,
            yielding: false,
            sizing: false,
            toolbar: Toolbar::default(),
            arranged: None,
            view: View {
                w: 1.0,
                h: 1.0,
                vertical: settings.vertical(),
                unlocked,
                ..Default::default()
            },
            scale: 1.0,
            settings,
        }
    }

    pub fn set_lyrics(&mut self, lyrics: Lyrics) {
        if !self.settled && self.same_words(&lyrics) {
            // 只是查完後補上來源、份數或更準的時間；字都一樣就不用重新進場
            for (row, line) in self.stage.rows.iter_mut().zip(&lyrics.lines) {
                row.line = line.clone();
            }
            self.lyrics = lyrics;
            return;
        }
        self.lyrics = lyrics;
        self.entering = !self.settled;
        self.ghosts = match self.settled {
            true => Vec::new(),
            false => std::mem::take(&mut self.words),
        };
        self.came = Tween::at(if self.settled { 1.0 } else { 0.0 });
        let vertical = self.settings.vertical();
        self.stage.set(&self.lyrics.lines, |l| shown(l, vertical));
        self.arranged = None;
    }

    /// 畫面上的每一句都和 next 一樣，時間可以不同
    fn same_words(&self, next: &Lyrics) -> bool {
        let (rows, vertical) = (&self.stage.rows, self.settings.vertical());
        !rows.is_empty()
            && self.lyrics.status == next.status
            && rows.len() == next.lines.len()
            && rows.iter().zip(&next.lines).all(|(row, line)| {
                row.text == shown(line, vertical)
                    && row.line.rest == line.rest
                    && row.line.translation == line.translation
                    && row.line.roman == line.roman
            })
    }

    /// 換成另一種樣子：重新排版，不接著原本的動畫
    pub fn leap(&mut self) {
        self.arranged = None;
        self.settled = true;
        self.island = Island::default();
        self.toolbar = Toolbar::default();
        self.pressed = None;
        self.sizing = false;
        self.unlock = Unlock::default();
        self.ghosts.clear();
        self.entering = false;
        self.came = Tween::at(1.0);
    }

    /// 正在唱的那句現在的文字
    pub fn line(&self) -> String {
        let row = self.stage.current.and_then(|i| self.stage.rows.get(i));
        row.map_or(String::new(), |r| r.text.clone())
    }

    pub fn greet(&mut self, words: String, now: f64) {
        self.greeting = Some((words, now));
    }

    fn position(&self, now: f64) -> f64 {
        self.tracker.position_at(now * 1000.0)
    }

    /// 歌詞唱到第幾秒
    pub(super) fn sung_to(&self, now: f64) -> f64 {
        self.position(now) + self.settings.lead + self.song_lead
    }

    /// 手上的封面是不是這首歌的
    pub(super) fn has_cover(&self) -> bool {
        let (Some(track), Some((title, artist))) = (&self.tracker.track, &self.cover) else {
            return false;
        };
        *title == track.title && *artist == track.artist
    }

    /// 封面和背景要不要留著。換歌時新封面會晚一點到，先留著上一張，等到了再直接換過去，
    /// 中間才不會暗一下
    pub(super) fn keeps_cover(&mut self, now: f64) -> bool {
        if self.has_cover() {
            self.outdated = None;
            return true;
        }
        self.tracker.track.is_some()
            && self.cover.is_some()
            && now - *self.outdated.get_or_insert(now) < COVER_WAIT
    }

    /// 要不要後面的桌面：字是折射玻璃，或底色是戰術玻璃。占滿螢幕時看不到後面，
    /// 改折射自己的背景；靈動島只有選半透明時才需要
    pub fn behind_glass(&self) -> bool {
        let s = &self.settings;
        match s.mode() {
            Mode::Window => {
                let ground = !s.locked || s.locked_backdrop > 0.0;
                s.material == "glass" || s.soft() && ground
            }
            Mode::Island => s.soft() && s.island_style == "clear",
            Mode::Full => false,
        }
    }

    /// 找歌詞和前奏的時候顯示封面；旁邊已經有了就不用
    fn wants_cover(&self, now: f64) -> bool {
        if !self.has_cover() || self.view.side_panel().is_some() || self.fold.get(now) > 0.0 {
            return false;
        }
        if self.lyrics.status == Status::Loading {
            return true;
        }
        let first = self.lyrics.lines.iter().find(|l| !l.rest);
        first.is_some_and(|l| l.time >= COVER_MIN && self.sung_to(now) < l.time - COVER_OUT)
    }

    pub(super) fn karaoke(&self) -> bool {
        match self.settings.karaoke.as_str() {
            "all" => true,
            "exact" => self.lyrics.timing == Timing::Exact,
            _ => false,
        }
    }

    pub(super) fn values(&self) -> Values {
        let s = &self.settings;
        let (index, count) = (self.lyrics.index, self.lyrics.count);
        // 圖示只有方向，數字旁邊寫明是提前還是延後
        let side = match self.song_lead {
            l if l > 0.0 => tr(["提前 ", "Early ", "早く "]),
            l if l < 0.0 => tr(["延後 ", "Late ", "遅く "]),
            _ => "",
        };
        let font = match s.font.as_str() {
            "tactical" => tr(["戰術", "Tactical", "タクティカル"]),
            "gothic" => tr(["黑體", "Sans", "ゴシック"]),
            "mincho" => tr(["明朝", "Serif", "明朝"]),
            "round" => tr(["圓體", "Rounded", "丸ゴシック"]),
            "kai" => tr(["楷體", "Kai", "楷書"]),
            "hand" => tr(["手寫", "Handwritten", "手書き"]),
            _ => tr(["預設", "Default", "既定"]),
        };
        Values {
            sizing: self.sizing,
            size: format!("{:.0}%", s.size() as f32 * 100.0 / s.sizes().2 as f32),
            // 封面旁邊已經有歌名了
            song: match s.fullscreen && !s.side_cover {
                true => song(&self.tracker).unwrap_or_default(),
                false => String::new(),
            },
            tools: s.tools.clone(),
            lead: format!("{side}{:.1}s", self.song_lead.abs()),
            font: font.into(),
            version: match index {
                _ if count == 0 => String::new(),
                Some(i) if i < count => format!("{}/{count}", i + 1),
                _ => format!("–/{count}"),
            },
        }
    }

    // ---------- 滑鼠 ----------

    pub fn point(&mut self, at: Option<(f32, f32)>, now: f64) {
        if at != self.pointer {
            self.pointed = now;
        }
        self.pointer = at;
        // 離開一陣子、鎖定，或把按鈕拿掉了，就換回原本的按鈕
        let s = &self.settings;
        let there = s.fullscreen || !s.locked && s.tools.iter().any(|t| t == "size");
        let away = self.idle(now) || at.is_none() && now - self.pointed >= AWAY;
        if !there || away && self.pressed.is_none() {
            self.sizing = false;
        }
    }

    /// 占滿螢幕時，滑鼠停了一陣子
    pub fn idle(&self, now: f64) -> bool {
        self.settings.fullscreen && self.pressed.is_none() && now - self.pointed >= IDLE
    }

    fn tool_at(&self, at: Option<(f32, f32)>) -> Option<Tool> {
        let (x, y) = at?;
        if self.settings.locked && !self.settings.fullscreen {
            // 工具列看不到，只有這個可以按
            let target = self.unlock.target()?;
            return target.contains(x, y).then_some(Tool::Unlock);
        }
        let mut buttons = self.toolbar.buttons.iter();
        buttons.find(|b| b.1.contains(x, y)).map(|b| b.0)
    }

    /// 回傳要執行的指令；時間按下就生效，按住會連續調整
    pub fn press(&mut self, at: (f32, f32), now: f64) -> Option<&'static str> {
        self.pointer = Some(at);
        self.pointed = now;
        if self.toolbar.slider.is_some_and(|r| r.contains(at.0, at.1)) {
            self.pressed = Some((Tool::Slider, f64::MAX));
            return None;
        }
        let tool = self.tool_at(Some(at));
        // 點其他地方就收起滑桿
        self.sizing &= tool == Some(Tool::Size);
        self.pressed = Some((tool?, now + HOLD));
        tool?.repeats().then_some(tool?.command())
    }

    /// 在同一個按鈕上放開才算按到；at 是 None 代表操作被系統中斷
    pub fn release(&mut self, at: Option<(f32, f32)>) -> Option<&'static str> {
        let (tool, _) = self.pressed.take()?;
        if tool == Tool::Slider || tool.repeats() || self.tool_at(at) != Some(tool) {
            return None;
        }
        if tool == Tool::Size {
            self.sizing = !self.sizing;
            return None;
        }
        Some(tool.command())
    }

    /// 正在拖滑桿，滑鼠離開視窗也算
    pub fn sliding(&self) -> bool {
        self.pressed.is_some_and(|p| p.0 == Tool::Slider)
    }

    pub fn sizing(&self) -> bool {
        self.sizing
    }

    /// 滑鼠在滑桿上的 x，換成目前模式的字級；沒有變就是 None
    pub fn size_at(&self, x: f32) -> Option<u32> {
        let rect = self.toolbar.slider.filter(|_| self.sliding())?;
        let (least, most, _) = self.settings.sizes();
        // 兩端各留半個圓鈕，和畫的一樣
        let half = 7.0 * self.view.bar_grow();
        let k = (x - rect.x - half) / (rect.w - half * 2.0).max(1.0);
        let step = if self.settings.fullscreen { 5.0 } else { 1.0 };
        let size = least as f32 + (most - least) as f32 * k.clamp(0.0, 1.0);
        let size = (size / step).round() * step;
        Some(size as u32).filter(|size| *size != self.settings.size())
    }

    /// 按住時到了該再調整一次的時間
    pub fn repeat(&mut self, now: f64) -> Option<&'static str> {
        let (tool, next) = self.pressed.as_mut()?;
        if !tool.repeats() || now < *next {
            return None;
        }
        *next = now + REPEAT;
        Some(tool.command())
    }

    // ---------- 畫面 ----------

    /// 現在有沒有動畫在跑
    pub fn moving(&self, now: f64) -> bool {
        let tweens = [
            self.panel,
            self.corners,
            self.inset,
            self.bar,
            self.covered,
            self.zoom,
            self.quiet,
            self.presence,
            self.arriving,
            self.came,
            self.titled,
            self.turned,
            self.regrouped,
            self.greeted,
            self.fold,
            self.glide,
            self.pictured,
            self.backdrop,
            self.frosted,
            self.tinted,
            self.ink[0],
            self.ink[1],
            self.ink[2],
        ];
        // 逐字亮起的時候也要一直重畫
        self.leaping
            || self.entering
            || self.greeting.is_some()
            || tweens.iter().any(|t| t.moving(now))
            || self
                .lights
                .iter()
                .any(|l| l.1.moving(now) || l.2.moving(now))
            || self.tactical.moving(now)
            || self.unlock.moving(now)
            || match self.settings.mode() {
                Mode::Island => self.island.moving(now),
                _ => self.stage.moving(now),
            }
    }

    /// 多久之後要再看一次
    pub fn next_step(&self, now: f64) -> f64 {
        if self.moving(now) {
            0.0 // 畫好後會等螢幕更新，不用自己等；系統的計時不準，會錯過下一次更新
        } else if self.tracker.playing || self.pressed.is_some() || self.unlock.visible() {
            0.030
        } else if self.settings.mode() == Mode::Island {
            0.05 // 滑鼠穿透時收不到通知，要自己看
        } else if self.pointer.is_some() {
            0.1
        } else {
            0.25
        }
    }

    /// 歌詞的字級，單位是實際像素
    fn em(&self) -> f32 {
        let s = &self.settings;
        let size = match self.view.full {
            true => self.view.full_size() * s.full_zoom as f32 / 100.0,
            false => (s.font_size as f32 * self.view.fit()).max(settings::MIN_FONT as f32),
        };
        size * self.scale
    }

    fn line_style(&self, row: &Row) -> Style {
        let em = self.em();
        let v = self.view.vertical;
        let stage = self.view.stage();
        Style {
            face: self.face,
            size: if row.line.rest { em * 0.5 } else { em },
            vertical: v,
            wrap: if v { stage.h } else { stage.w } * self.scale,
            spacing: match (row.line.rest, v) {
                (true, _) => 0.5,
                (_, true) => 0.1,
                _ => 0.0,
            },
            leading: if v { 1.5 } else { 1.28 },
            center: !v && !self.settings.soft(),
            trim: false,
        }
    }

    fn arrange(&mut self, text: &Rasterizer, size: (u32, u32), scale: f32, now: f64) {
        let s = &self.settings;
        let mut next = Arranged {
            view: View {
                w: size.0 as f32 / scale,
                h: size.1 as f32 / scale,
                vertical: s.vertical(),
                unlocked: !s.locked || s.fullscreen,
                full: s.fullscreen,
                island: false,
                // 沒有歌的時候不用留位置
                side: s.cover_open() && self.tracker.track.is_some(),
                // 沒有底色時只標出目前這句，不用讓位
                strips: s.tactical && (!s.locked || s.locked_backdrop > 0.0),
                soft: s.soft(),
            },
            scale,
            font: s.face_name().into(),
            look: crate::render::tactical::skin(),
            size: 0.0,
            lead: s.lead + self.song_lead,
            most: s.max_lines,
            notes: (s.translation, s.roman),
            values: self.values(),
        };
        next.size = match s.fullscreen {
            true => s.full_zoom as f32,
            false => s.font_size as f32,
        };
        let index = self.stage.index_at(self.sung_to(now));
        let fresh = self.arranged.as_ref() != Some(&next);
        if !fresh && index == self.stage.current {
            return;
        }
        let v = next.view.vertical;
        let next_soft = next.view.soft;
        let mut jump = false;
        if fresh {
            let area = self.area(now);
            (self.view, self.scale) = (next.view, scale);
            let japanese = if self.lyrics.lines.is_empty() {
                v || lang::now() == Lang::Ja
            } else {
                is_japanese(&self.lyrics.lines)
            };
            self.face = face(&next.font, japanese);
            let width = |s: &str| {
                let style = label_style(f32::MAX);
                text.measure(s, &style).map_or(0.0, |m| m.0)
            };
            let toolbar = next.view.toolbar(&next.values, &width);
            // 只差工具列的數字時不用重量每一句
            let like = |side: bool| {
                self.arranged.as_ref().is_some_and(|o| {
                    let view = View { side, ..o.view };
                    (view, o.scale, &o.font, o.size, o.notes)
                        == (next.view, scale, &next.font, next.size, next.notes)
                })
            };
            let same = self
                .arranged
                .as_ref()
                .is_some_and(|o| o.view.unlocked == next.view.unlocked && like(o.view.side));
            // 視窗大小沒變時，每一句從原本的地方移到新的位置；拖曳縮放時直接到位
            let old = self.arranged.as_ref().map(|o| {
                let view = View {
                    side: next.view.side,
                    unlocked: next.view.unlocked,
                    ..o.view
                };
                (view == next.view && o.scale == scale, o.size)
            });
            let folding = !same && old.is_some_and(|o| o.0);
            let zoom = old.map_or(1.0, |o| next.size / o.1);
            match folding {
                true => self.regroup(toolbar, now),
                false => (self.toolbar, self.regrouped) = (toolbar, Tween::at(1.0)),
            }
            if !same {
                let open = next.view.side_panel().is_some() as u8 as f32;
                self.glide = Tween::at(1.0);
                if folding {
                    self.leaving = area;
                    self.glide = Tween::default();
                    self.glide.go(1.0, now, FOLD);
                    self.fold.go(open, now, FOLD);
                } else {
                    self.fold = Tween::at(open);
                    jump = true;
                }
                let mut stage = std::mem::take(&mut self.stage);
                for row in &mut stage.rows {
                    let note = self.note(&row.line);
                    row.note = if v { widen(&note) } else { note };
                }
                let pad = self.padding() * 2.0;
                let area = self.view.stage();
                let room = if v { area.w } else { area.h } * scale;
                let measure = |row: &Row| {
                    // 各行平均分配不影響行數
                    let mut size = self.extent(text, row, false);
                    if pad + self.em() * 0.16 + self.block(&size) > room {
                        size.note = (0.0, 0.0); // 放不下時先收小字
                    }
                    // 有小字時多留一點，才看得出小字屬於哪一句
                    let apart = if size.note == (0.0, 0.0) {
                        0.0
                    } else {
                        self.em() * 0.16
                    };
                    (size, pad + apart + self.block(&size))
                };
                stage.measure(measure, folding.then_some((now, zoom)));
                self.stage = stage;
            }
            self.arranged = Some(next);
        }
        // 拖進度條時直接跳過去
        let place = |i: Option<usize>| i.map_or(-1, |i| i as i64);
        let far = (place(index) - place(self.stage.current)).abs() > 1;
        self.stage.current = index;
        let stage = self.view.stage();
        let plan = Plan {
            room: if v { stage.w } else { stage.h } * scale,
            rest: if v || next_soft { 0.72 } else { 1.0 },
            most: self.settings.max_lines,
            follow: self.settings.motion == "follow",
        };
        self.stage.arrange(plan, now, jump || far);
        if std::mem::take(&mut self.entering) {
            self.stage.enter(plan, self.em() * 1.3, now);
        }
    }

    /// 歌詞旁邊的小字：讀音和翻譯
    pub(super) fn note(&self, line: &lyrics::Line) -> String {
        let s = &self.settings;
        let kinds = [(s.roman, &line.roman), (s.translation, &line.translation)];
        let shown = kinds.iter().filter(|k| k.0).filter_map(|k| k.1.as_deref());
        shown.collect::<Vec<_>>().join("\n")
    }

    /// 換工具列；按鈕變了就從原本的位置滑過去
    pub(super) fn regroup(&mut self, next: Toolbar, now: f64) {
        if !next.like(&self.toolbar) {
            self.was = self.toolbar.between(&self.was, self.regrouped.get(now));
            self.regrouped = Tween::at(if self.was.buttons.is_empty() {
                1.0
            } else {
                0.0
            });
            self.regrouped.go(1.0, now, 0.26);
        }
        self.toolbar = next;
    }

    /// 小字用歌詞的樣式縮小；翻譯是中文，要用中文字形
    fn note_style(&self, row: &Row) -> Style {
        let style = self.line_style(row);
        let font = match self.settings.face_name() {
            "auto" if self.face.japanese && self.face == face("mincho", true) => "mincho",
            font => font,
        };
        Style {
            face: face(font, false),
            size: (style.size * NOTE).max((LEAST * self.scale).min(style.size)),
            leading: 1.35,
            ..style
        }
    }

    fn extent(&self, text: &Rasterizer, row: &Row, center: bool) -> Extent {
        let measure = |words: &str, style: Style| {
            let center = center && style.center;
            text.measure(words, &Style { center, ..style })
                .unwrap_or_default()
        };
        Extent {
            main: measure(&row.text, self.line_style(row)),
            note: match row.note.is_empty() {
                true => (0.0, 0.0),
                false => measure(&row.note, self.note_style(row)),
            },
        }
    }

    /// 歌詞加上小字，沿著捲動方向占多少
    fn block(&self, size: &Extent) -> f32 {
        let along = |s: (f32, f32)| if self.view.vertical { s.0 } else { s.1 };
        let note = along(size.note);
        let gap = if note > 0.0 {
            self.em() * NOTE_GAP
        } else {
            0.0
        };
        along(size.main) + gap + note
    }

    /// 歌詞現在的範圍，收放封面的途中在新舊之間
    fn area(&self, now: f64) -> Rect {
        let (a, b, k) = (self.leaving, self.view.stage(), self.glide.get(now));
        let mix = |a: f32, b: f32| if k >= 1.0 { b } else { a + (b - a) * k };
        Rect::new(mix(a.x, b.x), mix(a.y, b.y), mix(a.w, b.w), mix(a.h, b.h))
    }

    /// 每一句前後留的空白
    fn padding(&self) -> f32 {
        self.em() * if self.view.vertical { 0.12 } else { 0.14 }
    }

    pub(super) fn animate(&mut self, now: f64) {
        let full = self.settings.fullscreen;
        let unlocked = !self.settings.locked || full;
        let panel = match (full, unlocked) {
            (true, _) => 1.0,
            (_, true) => 0.78,
            _ => self.settings.locked_backdrop as f32,
        };
        self.panel.go(panel, now, 0.2);
        let framed = unlocked && !full;
        self.corners.go(if framed { 0.7 } else { 0.0 }, now, 0.2);
        let covered = self.keeps_cover(now);
        self.backdrop.go((full && covered) as u8 as f32, now, 0.8);
        let color = match self.settings.color.as_str() {
            // 封面還沒到時先留著上一首的顏色
            "cover" => self.has_cover().then_some(self.accent),
            color => Some(rgb(color)),
        };
        for (ink, to) in self.ink.iter_mut().zip(color.into_iter().flatten()) {
            ink.go(to, now, 0.6);
        }
        self.pictured.go(covered as u8 as f32, now, 0.8);
        self.inset.go(if unlocked { 4.0 } else { 14.0 }, now, 0.26);
        let away = self.pointer.is_none() || self.idle(now);
        let hidden = self.view.bar_on_hover() && away && self.pressed.is_none();
        let bar = unlocked && !hidden;
        // 解鎖時立刻出現；小視窗才慢慢浮現
        let time = if unlocked && self.view.bar_on_hover() {
            0.3
        } else {
            0.0
        };
        self.bar.go(bar as u8 as f32, now, time);

        let cover = self.wants_cover(now);
        self.covered.go(cover as u8 as f32, now, 0.7);
        self.zoom.go(if cover { 1.0 } else { 0.94 }, now, 1.2);

        let greets = self.greeting.as_ref().is_some_and(|g| now < g.1 + GREET);
        self.greeted.go(greets as u8 as f32, now, 0.5);
        if !greets && !self.greeted.moving(now) {
            self.greeting = None;
        }

        // 等 4 秒再淡出，換歌時才不會閃
        self.came.go(1.0, now, 0.45);
        self.turned.go(0.0, now, 0.8);

        let quiet = !unlocked && self.lyrics.lines.is_empty() && !cover && !greets;
        if !quiet {
            self.quiet_since = None;
            self.quiet.go(1.0, now, 0.18);
        } else if now - *self.quiet_since.get_or_insert(now) >= 4.0 {
            self.quiet.go(0.0, now, 0.6);
        }
    }

    /// glass：桌面畫面已經準備好，可以畫玻璃
    pub fn picture(
        &mut self,
        text: &Rasterizer,
        size: (u32, u32),
        scale: f32,
        glass: bool,
        now: f64,
    ) -> Picture {
        let song = self.tracker.track.as_ref();
        let song = song.map_or(String::new(), |t| format!("{}|{}", t.title, t.artist));
        self.tactical
            .step(self.settings.tactical, self.settings.soft(), &song, now);
        let island = self.settings.mode() == Mode::Island;
        let mut picture = match island {
            true => self.island(text, size, scale, glass, now),
            false => self.window(text, size, scale, glass, &song, now),
        };
        self.settled = false;
        let k = self.presence.get(now);
        if k < 1.0 {
            let (w, h) = (size.0 as f32 / scale, size.1 as f32 / scale);
            // 靈動島往上收，其他的往後退並淡出
            if island {
                let r = self.island.rect;
                picture.place.y = -(r.y + r.h + 4.0) * (1.0 - k);
                return picture;
            }
            let zoom = 0.9 + 0.1 * k;
            picture.place = Place {
                x: w * (1.0 - zoom) / 2.0,
                y: h * (1.0 - zoom) / 2.0 + (h * 0.08).min(40.0) * (1.0 - k),
                zoom,
            };
            picture.opacity *= k;
            picture.texts.iter_mut().for_each(|t| t.paint.opacity *= k);
            picture.decor.iter_mut().for_each(|s| s.opacity *= k);
            picture.art.iter_mut().for_each(|a| a.opacity *= k);
        }
        picture
    }

    fn window(
        &mut self,
        text: &Rasterizer,
        size: (u32, u32),
        scale: f32,
        glass: bool,
        song: &str,
        now: f64,
    ) -> Picture {
        self.arrange(text, size, scale, now);
        self.animate(now);
        let v = self.view.vertical;
        let color = self.ink.map(|c| c.get(now));
        // 占滿螢幕時折射自己畫的背景，那裡已經有底色了
        let refract = self.view.full && self.settings.material == "glass";
        let soft = self.tactical.soft(now);
        self.tinted.go(self.has_cover() as u8 as f32, now, 0.6);
        self.frosted
            .go((glass && self.settings.soft()) as u8 as f32, now, 0.25);
        let glass = glass && self.settings.material == "glass" || refract;
        // 有底色時字不用描邊；沒有底色的小視窗還是要，才看得清楚
        let calm = soft
            * match self.view.full {
                true => 1.0,
                false => (self.panel.get(now) / 0.78).min(1.0),
            };
        let ground = color_of(v);
        let opacity = self.quiet.get(now);
        let greeted = self.greeted.get(now);
        let covered = self.covered.get(now) * (1.0 - greeted);
        let base = Paint {
            color,
            ground,
            panel: self.panel.get(now),
            stroke: if v { 0.0425 } else { 0.06 } * (1.0 - 0.7 * calm),
            shadow: if v { 0.85 } else { 0.6 } * (1.0 - 0.45 * calm),
            ..Default::default()
        };

        let mut texts = Vec::new();
        let mut targets = Vec::new();
        let lines = opacity * (1.0 - self.covered.get(now)) * (1.0 - greeted);
        if lines > 0.0 {
            self.lines(
                text,
                &Paint {
                    glass,
                    panel: if refract { 0.0 } else { base.panel },
                    opacity: lines,
                    ..base
                },
                now,
                &mut texts,
                &mut targets,
            );
            let came = self.came.get(now);
            let paint = Paint {
                opacity: lines * came,
                shadow: 0.8,
                ..base
            };
            let far = self.em() * 0.9;
            if self.lyrics.lines.is_empty() {
                let from = texts.len();
                self.middle(text, message(self.lyrics.status), 1.0, &paint, &mut texts);
                self.slide(&mut texts[from..], far * (1.0 - came));
            }
            self.words = texts.clone();
            // 上一首的歌詞往前離開
            let mut ghosts = std::mem::take(&mut self.ghosts);
            if came < 1.0 {
                let mut leaving = ghosts.clone();
                self.slide(&mut leaving, -far * came);
                for t in &mut leaving {
                    t.paint.opacity *= (1.0 - came * 1.5).max(0.0);
                }
                texts.extend(leaving);
            } else {
                ghosts.clear();
            }
            self.ghosts = ghosts;
        }
        if let Some((words, start)) = self.greeting.as_ref().filter(|_| greeted > 0.0) {
            let letters = words.chars().count() as f32 + 1.0;
            let paint = Paint {
                opacity: opacity * greeted,
                progress: ((now - start - 0.3) / 1.4).clamp(0.0, 1.0) as f32 * letters,
                dim: 1.0,
                ..base
            };
            self.middle(text, words, 1.6, &paint, &mut texts);
        }
        let mut art = None;
        if covered > 0.0 && opacity > 0.0 {
            let from = texts.len();
            let mut cover = self.credit(text, &base, None, covered * opacity, now, &mut texts);
            // 從下面浮上來，離開時沉下去
            let drop = (1.0 - covered) * self.view.h * 0.07;
            cover.rect.y += drop;
            texts[from..]
                .iter_mut()
                .for_each(|t| t.at.1 += drop * scale);
            art = Some(cover);
        }
        let fold = self.fold.get(now);
        if let Some(mut panel) = self.view.panel().filter(|_| fold > 0.0) {
            // 往所在的邊緣滑出去
            if self.view.above() {
                panel.y -= (panel.y + panel.h) * (1.0 - fold);
            } else {
                panel.x -= (panel.x + panel.w) * (1.0 - fold);
            }
            // 占滿螢幕時封面和背景一樣一直都在
            let opacity = if self.view.full { fold } else { fold * opacity };
            let mut titles = Vec::new();
            art = Some(self.credit(text, &base, Some(panel), opacity, now, &mut titles));
            // 換歌時舊的歌名往上走，新的跟著上來
            if self.title.0 != song {
                self.old_title = std::mem::take(&mut self.title.1);
                self.title.0 = song.into();
                let fresh = self.old_title.is_empty();
                self.titled = Tween::at(if fresh { 1.0 } else { 0.0 });
                self.titled.go(1.0, now, 0.5);
            }
            self.title.1 = titles.clone();
            let k = self.titled.get(now);
            let move_by = |t: &Text, dy: f32, fade: f32| {
                let mut t = t.clone();
                t.at.1 += dy * t.style.size;
                t.paint.opacity *= fade;
                t
            };
            if k < 1.0 {
                let old = self.old_title.iter();
                texts.extend(old.map(|t| move_by(t, -k, (1.0 - k * 1.6).max(0.0))));
            }
            texts.extend(titles.iter().map(|t| move_by(t, 1.0 - k, k)));
        }
        let decor = self.decor(text, art, &targets, opacity, now);
        let arriving = self.arriving.get(now);
        let shown = self.bar.get(now) * arriving;
        // 工具列從下緣滑上來
        let lift = match self.view.bar_on_hover() {
            true => (1.0 - shown) * (self.toolbar.rect.h + 24.0) * 0.7,
            false => (1.0 - shown) * 12.0,
        };
        let whole = Rect::new(0.0, 0.0, self.view.w, self.view.h);
        let unseen = opacity < 0.5 || arriving < 1.0;
        self.follow_unlock(text, whole, (self.view.h, false), unseen, now);
        let bar = self.bar(now, shown, lift);
        let bar = bar.or_else(|| self.unlock_bar(now));
        if arriving < 1.0 {
            // 換樣子的途中是一般樣式，到了再慢慢變成玻璃
            for t in std::mem::take(&mut texts) {
                frost(t, 1.0 - arriving, &mut texts);
            }
        }
        let ground = color_of(v);
        Picture {
            size,
            scale,
            color,
            ground,
            panel: self.panel.get(now),
            backdrop: self.backdrop.get(now),
            refract,
            radius: match self.settings.style() {
                "tactical" => 0.0,
                _ => self.view.radius(),
            },
            frost: self.frosted.get(now) * soft,
            veil: 0.62,
            tint: self.tinted.get(now),
            soft,
            // 占滿螢幕時背景一直都在，只有歌詞淡出
            opacity: if self.view.full { 1.0 } else { opacity },
            corners: (self.corners.get(now) * arriving, self.inset.get(now)),
            art,
            past: self.turned.get(now),
            sharp: self.settings.style() == "tactical",
            decor,
            texts,
            bar,
            ..Default::default()
        }
    }

    /// 歌曲播到哪裡、第幾句，戰術介面要寫出來的
    pub(super) fn state(&self, now: f64) -> tactical::State {
        // 間奏的圓點不算一句
        let sung = self.stage.rows.iter().filter(|r| !r.line.rest);
        let starts: Vec<f64> = sung.map(|r| r.line.time).collect();
        let current = self.stage.current.map_or(0, |i| {
            let past = self.stage.rows.iter().take(i + 1);
            past.filter(|r| !r.line.rest).count()
        });
        tactical::State {
            color: self.ink.map(|c| c.get(now)),
            playing: self.tracker.playing,
            time: (self.position(now), self.tracker.duration()),
            line: (current, starts.len()),
            starts,
            pixel: 1.0 / self.scale,
        }
    }

    /// 戰術介面的線條和編號
    fn decor(
        &self,
        text: &Rasterizer,
        art: Option<Art>,
        targets: &[Target],
        opacity: f32,
        now: f64,
    ) -> Vec<Sheet> {
        let view = &self.view;
        let state = self.state(now);
        let panel = tactical::Panel {
            w: view.w,
            h: view.h,
            full: view.full,
            vertical: view.vertical,
            headed: view.headed(),
            footed: view.footed(),
            grow: view.grow(),
            solid: self.panel.get(now),
            framed: self.corners.get(now) / 0.7,
            floor: match view.unlocked && !view.bar_on_hover() {
                true => self.toolbar.rect.y,
                false => view.h,
            },
            stage: view.stage(),
            art: art.filter(|a| a.opacity > 0.3).map(|a| a.rect),
            under: match view.credit(view.side_panel()) {
                plan if plan.below && plan.title => plan.gap,
                _ => 0.0,
            },
            targets,
            state: &state,
            radius: view.radius(),
            round: self.round(),
            covered: self.bar.get(now) * self.arriving.get(now),
        };
        // 占滿螢幕時底色一直都在，只有歌詞淡出
        let opacity = if view.full { 1.0 } else { opacity };
        self.tactical.sheet(&panel, opacity, now, &|words, style| {
            text.measure(words, style).unwrap_or_default()
        })
    }

    /// 封面的圓角是邊長的幾倍
    fn round(&self) -> f32 {
        match (self.settings.soft(), self.view.full) {
            (false, _) => 0.025,
            (_, true) => 0.06,
            _ => 0.11,
        }
    }

    /// 沿著捲動方向移動，正的是還沒到
    fn slide(&self, texts: &mut [Text], by: f32) {
        for t in texts {
            match self.view.vertical {
                true => t.at.0 -= by,
                false => t.at.1 += by,
            }
        }
    }

    fn lines(
        &mut self,
        text: &Rasterizer,
        base: &Paint,
        now: f64,
        out: &mut Vec<Text>,
        targets: &mut Vec<Target>,
    ) {
        let (v, s) = (self.view.vertical, self.scale);
        let sides = |r: Rect| [r.x, r.y, r.x + r.w, r.y + r.h].map(|c| c * s);
        let [left, top, right, bottom] = sides(self.area(now));
        let edge = self.view.edge() * s;
        let mut clip = [left, top, right, bottom];
        if self.glide.moving(now) {
            // 收放途中，一行的長度方向放寬到新舊兩個範圍，才不會切到字
            let (a, b) = (sides(self.leaving), sides(self.view.stage()));
            let along = if v { [1, 3] } else { [0, 2] };
            clip[along[0]] = a[along[0]].min(b[along[0]]);
            clip[along[1]] = a[along[1]].max(b[along[1]]);
        }
        let base = Paint {
            clip,
            fade: if v {
                [edge, 0.0, 0.0, 0.0]
            } else {
                [0.0, 0.0, 0.0, edge]
            },
            ..*base
        };
        let t = self.sung_to(now);
        let karaoke = self.karaoke();
        // 戰術玻璃靠左排，遠的句子模糊；小視窗的字小，模糊少一點
        let soft = self.settings.soft();
        let haze = match (soft, self.view.full) {
            (false, _) => 0.0,
            (_, true) => 0.03,
            _ => 0.012,
        };
        // 全螢幕時，目前這句的上面要寫第幾句
        let lift = match soft && self.view.full && !v {
            true => self.em() * 0.36,
            false => 0.0,
        };
        for i in 0..self.stage.rows.len() {
            let row = &self.stage.rows[i];
            let opacity = row.opacity.get(now);
            if opacity <= 0.0 {
                continue;
            }
            let style = self.line_style(row);
            let size = match row.size {
                Some(size) => size,
                None => {
                    let mut size = self.extent(text, row, true);
                    if row.extent.note == (0.0, 0.0) {
                        size.note = (0.0, 0.0);
                    }
                    size
                }
            };
            let block = self.block(&size);
            let small = (size.note != (0.0, 0.0)).then(|| self.note_style(row));
            let row = &mut self.stage.rows[i];
            row.size = Some(size);
            let k = row.scale.get(now);
            let blur = row.blur.get(now) * haze;
            let above = row.past.get(now) * lift;
            let middle = row.shift.get(now) + row.start + row.depth / 2.0 - above;
            let at = if v {
                // 由右往左排；縮小時頂端仍然對齊
                (right - middle + (block / 2.0 - size.main.0) * k, top)
            } else {
                (
                    match soft {
                        true => left,
                        false => (left + right - size.main.0 * k) / 2.0,
                    },
                    top + middle - block * k / 2.0,
                )
            };
            let focus = row.focus.get(now);
            if focus > 0.0 && !row.line.rest {
                targets.push(Target {
                    rect: Rect::new(at.0 / s, at.1 / s, size.main.0 * k / s, size.main.1 * k / s),
                    focus: focus * opacity * base.opacity,
                });
            }
            let full = row.text.chars().count() as f32 + 1.0;
            let sung = if focus <= 0.0 {
                0.0
            } else if karaoke {
                progress(&row.line, t)
            } else {
                full
            };
            let wave = if karaoke && !row.line.rest {
                ripple(sung, full, focus, t)
            } else {
                [0.0; 2]
            };
            if let Some(style) = small {
                let at = if v {
                    (right - middle - block * k / 2.0, top)
                } else {
                    (
                        match soft {
                            true => left,
                            false => (left + right - size.note.0 * k) / 2.0,
                        },
                        top + middle + (block / 2.0 - size.note.1) * k,
                    )
                };
                out.push(Text {
                    text: row.note.clone(),
                    style,
                    at,
                    paint: Paint {
                        opacity: base.opacity * opacity * 0.78,
                        progress: row.note.chars().count() as f32 + 1.0,
                        scale: k,
                        blur,
                        ..base
                    },
                });
            }
            out.push(Text {
                text: row.text.clone(),
                style,
                at,
                paint: Paint {
                    opacity: base.opacity * opacity,
                    // 玻璃唱完換下一句時，顏色跟著退掉
                    progress: if base.glass { sung * focus } else { sung },
                    wave,
                    dim: if karaoke { focus } else { 0.0 },
                    scale: k,
                    blur,
                    ..base
                },
            });
        }
    }

    /// 在歌詞區正中央寫一句話
    fn middle(
        &self,
        text: &Rasterizer,
        words: &str,
        zoom: f32,
        paint: &Paint,
        out: &mut Vec<Text>,
    ) {
        if words.is_empty() {
            return;
        }
        let (v, s) = (self.view.vertical, self.scale);
        let area = self.view.status();
        let style = Style {
            face: self.face,
            size: (self.view.w.min(self.view.h) * 0.06).clamp(11.0, 17.0 * self.view.grow())
                * zoom
                * s,
            vertical: v,
            wrap: if v { area.h } else { area.w } * s,
            spacing: if v { 0.12 } else { 0.0 },
            leading: if v { 1.9 } else { 1.4 },
            center: !v,
            trim: false,
        };
        let (w, h) = text.measure(words, &style).unwrap_or_default();
        out.push(Text {
            text: words.into(),
            at: (
                (area.x + area.w / 2.0) * s - w / 2.0,
                (area.y + area.h / 2.0) * s - h / 2.0,
            ),
            style,
            paint: *paint,
        });
    }

    fn credit(
        &self,
        text: &Rasterizer,
        base: &Paint,
        panel: Option<Rect>,
        opacity: f32,
        now: f64,
        out: &mut Vec<Text>,
    ) -> Art {
        let area = panel.unwrap_or(self.view.cover());
        let mut plan = self.view.credit(panel);
        // 旁邊的歌名一直都在，封面還沒到就只寫字
        let mut picture = 1.0;
        if panel.is_some() {
            picture = self.pictured.get(now);
            if picture <= 0.0 {
                (plan.art, plan.gap) = (0.0, 0.0);
            }
        }
        let s = self.scale;
        // 戰術介面的歌名和封面的左緣對齊
        let flush = self.settings.tactical && panel.is_some() && plan.below && plan.art > 0.0;
        let room = if flush {
            plan.art
        } else if plan.below {
            area.w
        } else {
            area.w - plan.art - plan.gap
        };
        let style = |size: f32| Style {
            face: self.face,
            size: size * s,
            vertical: false,
            wrap: room.max(1.0) * s,
            spacing: 0.0,
            leading: 1.3,
            center: false,
            trim: true,
        };
        let playing = self.tracker.track.as_ref().filter(|_| panel.is_some());
        let (title, artist) = match playing {
            Some(track) => (track.title.clone(), track.artist.clone()),
            None if panel.is_some() => Default::default(),
            None => self.cover.clone().unwrap_or_default(),
        };
        let mut parts = vec![(title, style(plan.size), 1.0)];
        if self.view.shows_artist() {
            parts.push((artist, style(plan.size * 0.72), 0.8));
        }
        parts.retain(|p| !p.0.is_empty() && plan.title);
        let sizes: Vec<(f32, f32)> = parts
            .iter()
            .map(|(words, style, _)| {
                let (w, h) = text.measure(words, style).unwrap_or_default();
                (w / s, h / s)
            })
            .collect();
        let between = plan.size * 0.2;
        let wide = sizes.iter().fold(0.0, |a: f32, b| a.max(b.0));
        let high =
            sizes.iter().map(|b| b.1).sum::<f32>() + between * sizes.len().saturating_sub(1) as f32;

        let (x, y, mut line_y) = if plan.below {
            let y = area.y + (area.h - plan.art - plan.gap - high) / 2.0;
            (
                area.x + (area.w - plan.art) / 2.0,
                y,
                y + plan.art + plan.gap,
            )
        } else {
            let x = area.x + (area.w - plan.art - plan.gap - wide) / 2.0;
            (
                x,
                area.y + (area.h - plan.art) / 2.0,
                area.y + (area.h - high) / 2.0,
            )
        };
        for ((words, style, alpha), (w, h)) in parts.into_iter().zip(sizes) {
            let left = if flush {
                x
            } else if plan.below {
                area.x + (area.w - w) / 2.0
            } else {
                x + plan.art + plan.gap
            };
            out.push(Text {
                text: words,
                style,
                at: (left * s, line_y * s),
                paint: Paint {
                    opacity: opacity * alpha,
                    shadow: 0.8,
                    ..*base
                },
            });
            line_y += h + between;
        }
        let zoom = if panel.is_some() {
            1.0
        } else {
            self.zoom.get(now)
        };
        let trim = plan.art * (1.0 - zoom) / 2.0;
        Art {
            rect: Rect::new(x + trim, y + trim, plan.art * zoom, plan.art * zoom),
            opacity: opacity * picture,
            round: self.round(),
        }
    }

    /// lift 是還有多遠才到位，從下面上來
    pub(super) fn bar(&mut self, now: f64, opacity: f32, lift: f32) -> Option<Bar> {
        let over = self.tool_at(self.pointer);
        let pressed = self.pressed.map(|p| p.0);
        for (tool, ..) in &self.toolbar.buttons {
            if self.lights.iter().all(|l| l.0 != *tool) {
                self.lights
                    .push((*tool, Tween::default(), Tween::default()));
            }
        }
        for (tool, hover, down) in &mut self.lights {
            let on = over == Some(*tool) && pressed.is_none_or(|p| p == *tool);
            hover.go(on as u8 as f32, now, 0.18);
            down.go((on && pressed.is_some()) as u8 as f32, now, 0.12);
        }
        if opacity <= 0.0 {
            return None;
        }
        let mut shown = self.toolbar.between(&self.was, self.regrouped.get(now));
        // 收放封面的箭頭不在工具列上，不用跟著走
        for (tool, rect, _) in &mut shown.buttons {
            if matches!(tool, Tool::Fold { .. }) {
                rect.y -= lift;
            }
        }
        shown.shift(0.0, lift);
        let t = &shown;
        // 歌曲進度照實際播放位置，不受歌詞提前或延後影響。以一個像素為單位，沒前進就不用重畫
        let duration = self.tracker.duration();
        let length = (self.toolbar.rect.w - 28.0).max(1.0) * self.scale;
        let progress = if duration > 0.0 {
            (self.position(now) / duration).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let mut labels: Vec<Label> = t
            .values
            .iter()
            .map(|(text, rect)| Label {
                text: text.clone(),
                rect: *rect,
                center: true,
                opacity: 1.0,
            })
            .collect();
        if let Some(rect) = t.song {
            labels.push(Label {
                text: song(&self.tracker).unwrap_or_else(|| match self.view.full {
                    true => String::new(),
                    false => tr([
                        "拖曳這裡移動視窗",
                        "Drag here to move",
                        "ここをドラッグして移動",
                    ])
                    .into(),
                }),
                rect,
                center: self.view.vertical && !self.view.full,
                opacity: 0.7,
            });
        }
        let light = |tool: &Tool| {
            let light = self.lights.iter().find(|l| l.0 == *tool);
            light.map_or((0.0, 0.0), |l| (l.1.get(now), l.2.get(now)))
        };
        Some(Bar {
            rect: t.rect,
            fill: if self.view.full {
                0.8
            } else if self.view.vertical || self.view.bar_on_hover() {
                0.94
            } else {
                0.0
            },
            round: if self.view.full {
                ROUND * self.view.bar_grow()
            } else {
                0.0
            },
            opacity,
            // 滑鼠移上去才出現的工具列會蓋住時間軸，才需要自己的
            track: match self.view.bar_on_hover() && !self.view.full && !self.view.island {
                true => 1.0,
                // 戰術玻璃的時間軸在全螢幕時讓位給工具列
                false if self.view.full => 1.0 - self.tactical.sharp(now),
                false => 1.0 - self.tactical.there(now),
            },
            progress: (progress * length).round() / length,
            slider: t.slider.map(|rect| {
                let (least, most, _) = self.settings.sizes();
                let at = (self.settings.size() - least) as f32 / (most - least) as f32;
                (rect, at)
            }),
            grow: self.view.bar_grow(),
            labels,
            buttons: t
                .buttons
                .iter()
                .map(|(tool, rect, label)| Button {
                    icon: tool.icon(),
                    label: label.clone(),
                    rect: *rect,
                    hover: light(tool).0,
                    down: light(tool).1,
                    strong: *tool == Tool::Size && self.sizing
                        || matches!(tool, Tool::Lock | Tool::Exit | Tool::Undock)
                            && !(self.view.island && *tool == Tool::Lock),
                })
                .collect(),
        })
    }

    pub fn view(&self) -> View {
        self.view
    }
}

/// 一句歌詞在畫面上的文字
fn shown(line: &lyrics::Line, vertical: bool) -> String {
    match &line.words {
        // 間奏的圓點只寫在逐字資料裡
        Some(dots) if line.rest => dots.iter().map(|w| w.text.as_str()).collect(),
        _ if vertical => widen(&line.text),
        _ => line.text.clone(),
    }
}

/// 底色
fn color_of(vertical: bool) -> [f32; 3] {
    match vertical {
        true => [28.0; 3],
        false => [12.0; 3],
    }
    .map(|c| c / 255.0)
}

pub fn song(tracker: &Tracker) -> Option<String> {
    let track = tracker.track.as_ref()?;
    Some(format!("{} – {}", track.title, track.artist))
}
