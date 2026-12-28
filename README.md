# 歌詞提詞器

懸浮在桌面上的 Spotify 同步歌詞，適用於 Windows。這裡提供安裝檔和自動更新，不含原始碼。

- 逐字提示，跟著唱到的地方亮起
- 日文歌自動用直書，其他語言用橫書
- 鎖定後滑鼠會穿透，不影響後面的視窗
- 可以調整字級、字體、顏色和歌詞時間

## 安裝

到 [Releases](https://github.com/yuli103/lyrics-teleprompter/releases) 下載 `lyrics-teleprompter_版本_x64-setup.exe` 並執行。

安裝檔沒有購買程式碼簽章憑證，Windows 可能會警告，按「其他資訊」→「仍要執行」。之後有新版本時，程式會詢問要不要更新。

需要 Windows 10 1809 以上和 Spotify 桌面版。

## 操作

| 動作 | 方式 |
|---|---|
| 移動 | 按住右鍵拖動，鎖定時也可以 |
| 調整大小 | 拖右下角 |
| 鎖定／解鎖 | `Ctrl+Alt+L`，或點系統匣圖示 |
| 顯示／隱藏 | `Ctrl+Alt+H` |
| 字放大／縮小 | `Ctrl+Alt+=`／`Ctrl+Alt+-` |
| 歌詞提前／延後 0.1 秒 | `Ctrl+Alt+.`／`Ctrl+Alt+,` |
| 歌詞不對 | 按「換歌詞」換下一份 |
| 其他設定 | 系統匣圖示按右鍵 |

## 連線與隱私

不需要登入，也不收集使用資料。程式只會連到：

- [LRCLIB](https://lrclib.net)：用歌名、歌手、專輯和長度查歌詞
- [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db)：下載逐字歌詞
- GitHub：檢查和下載更新

設定存在 `%APPDATA%\dev.yl.lyrics-teleprompter`。

## 使用的素材

- 歌詞來自 LRCLIB 和 AMLL TTML DB，著作權屬於原作者。
- 圖示來自 [Lucide](https://lucide.dev)（ISC 授權）。
- 內嵌字型來自 [Fontsource](https://fontsource.org)，都採用 SIL Open Font License 1.1，授權全文見 [FONTS.md](FONTS.md)。

這不是 Spotify 的官方程式，與 Spotify 沒有關係。
