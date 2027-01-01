[English](CONTRIBUTING.md) | **繁體中文**

# 參與開發

詞島 Lyrisle 是 Windows 上的同步歌詞，支援 Spotify 和 YouTube Music，用 Rust 和 [Tauri](https://v2.tauri.app) 製作。操作方式見 [README.zh-TW.md](README.zh-TW.md)。

送出的修改會以 [GPL-3.0](LICENSE) 授權公開。請不要在測試或範例裡放真實歌曲的歌詞。

## 開發

需要 Node.js 22.12 以上、[Rust](https://rustup.rs)，以及 Visual Studio Build Tools 的「使用 C++ 的桌面開發」。

```bash
npm install
npm run dev      # 開發模式，改程式會自動重新編譯
npm run demo     # 不開 Spotify，用測試歌詞看效果
npm run build    # 產生安裝檔，在 src-tauri/target/release/installer
npm test         # 發布流程的測試
cd src-tauri && cargo test --workspace
```

畫面不用開程式就能檢查：`cargo test --workspace previews` 會把各種版面畫成圖，存在 `src-tauri/target/preview`。視窗行為用 `cargo test --lib real_ -- --ignored --nocapture --test-threads=1`，會在螢幕上短暫開幾個小視窗。

除錯版可以用環境變數 `LYRICS_TEST_SERVER` 把歌詞請求導到本機的測試伺服器，正式版會忽略。

## 程式結構

| 位置 | 用途 |
|---|---|
| `src-tauri/crates/lyrics/` | 歌詞搜尋、比對、逐字推算、進度推算，以及目前這首歌要用哪一份。不依賴 Windows |
| `src-tauri/src/overlay/` | 畫面內容：排版、捲動、工具列、封面、靈動島（`island.rs`）、切換樣子的動畫（`morph.rs`）、戰術介面（`tactical.rs`），並接上播放狀態與歌詞 |
| `src-tauri/crates/render/` | 繪製：文字、折射玻璃、擷取後面的畫面，更新和安裝用的卡片（`card.rs`），設定視窗的控制項（`panel.rs`），以及戰術介面共用的圖形（`tactical.rs`） |
| `src-tauri/crates/setup/` | 安裝程式：自己畫的畫面，包著 Tauri 產生的 NSIS 安裝檔，在背後安靜執行；改名前的版本由 `old.rs` 換掉 |
| `src-tauri/fonts/` | 隨程式附上的字型，由 `scripts/fonts.py` 產生 |
| `src-tauri/src/media.rs` | 讀取 Windows 系統媒體控制（SMTC），並分辨瀏覽器裡的 YouTube Music 和一般影片 |
| `src-tauri/src/window.rs` | 視窗本身：位置、拖曳、縮放、滑鼠穿透 |
| `src-tauri/src/drag.rs` | 按住右鍵拖動視窗 |
| `src-tauri/src/hotkeys.rs` | 快捷鍵：預設值、使用者改過的，以及向系統登記 |
| `src-tauri/src/tray.rs` | 系統匣選單 |
| `src-tauri/src/preferences.rs` | 設定視窗裡有哪些設定，以及怎麼套用 |
| `src-tauri/src/finder.rs` | 「換歌詞」視窗：換下一份、手動搜尋和匯入 LRC 檔 |
| `src-tauri/src/autostart.rs` | 開機時自動啟動 |
| `src-tauri/src/update.rs` | 檢查、下載新版，顯示更新內容 |
| `scripts/build.js` | 打包安裝檔 |
| `scripts/licenses.js` | 收集 Rust 套件的授權全文，放進安裝檔 |
| `scripts/release.js` | 維護者發布新版用：測試、打包、簽章並上傳到 GitHub Releases |
| `README*.md`、`CHANGELOG*.md` | 說明和更新紀錄，有繁體中文、English、日本語三種，改功能時三份要一起改 |
| `images/` | 說明頁的圖，由 `cargo test --lib showcase` 和各個預覽測試畫出 |
| `src-tauri/src/lib.rs` | 啟動、快捷鍵、設定、共用的指令 |
| `src-tauri/src/artwork.rs` | 替瀏覽器給的小封面找清晰的大圖 |
| `src-tauri/src/net.rs` | 下載歌詞和封面，只允許連到 LRCLIB、AMLL TTML DB 和 iTunes 目錄 |

## 找歌詞的順序

1. AMLL TTML DB 的逐字歌詞，和 LRCLIB 的逐句時間核對，排除不同版本。
2. LRCLIB 的逐字歌詞（[Lyricsfile](https://github.com/tranxuanthang/lyricsfile)）。
3. 只有逐句時間時，依音節數推算。

使用者手動挑的或匯入的歌詞（`own.rs`，存在 `own-lyrics.json`）一律排在最前面。

比對規則寧可找不到也不要配錯：歌名、歌手、長度與語言版本都要相符，同一首歌有多筆時採用多數一致的那份。

## 已知限制

- 歌詞質感選「折射玻璃」時，小視窗的歌詞在截圖、錄影和分享畫面都拍不到；全螢幕折射的是自己的背景，可以拍到。
- 靈動島不用折射玻璃，改用自己的底色；切換樣子的途中，玻璃的字會暫時變成一般樣式。
- 翻譯和羅馬拼音只有 AMLL 的歌詞才有；匯入的 LRC 檔在同一個時間另外放一行翻譯時也會顯示。少數檔案把翻譯放在檔頭，目前不會顯示。
- 歌詞視窗範圍內的右鍵拖曳都會變成移動視窗，後面的程式收不到；單按右鍵不受影響。
- 獨占全螢幕的遊戲會蓋住視窗，要改用無邊框視窗模式。
