//! 示範模式：不開 Spotify 也能看效果。歌詞是自己寫的測試句。

use crate::{lrclib::parse_lrc, Line};

pub const DURATION: f64 = 40.0;

pub fn lines() -> Vec<Line> {
    parse_lrc(
        "[00:02.00]<00:02.00>夜<00:02.40>燈<00:02.90>一<00:03.10>盞<00:03.40>一<00:03.60>盞<00:03.90>亮<00:04.30>起<00:04.70>來<00:05.70>
[00:06.00]鍵盤的聲音慢慢變輕
[00:10.00]窓の外に小さな風が吹く
[00:14.00]「今日のこと」は、ここに置いていこう！
[00:18.00]This line is deliberately long so you can check how wrapping behaves on a narrow window
[00:23.00]
[00:27.00]凌晨3點，把沒寫完的句子留給明天
[00:31.00]讓指尖先找到下一個和弦
[00:35.00]就這樣輕輕地彈到天亮",
    )
}
