[English](README.md) | **繁體中文** | [日本語](README.ja.md)

<div align="center">

<img src="images/app-icon.png" alt="Lyrisle" width="96">

# 詞島 Lyrisle

**讓歌詞浮在桌面上，唱到哪裡，亮到哪裡。**

為 Windows 上的 Spotify 和 YouTube Music 打造的同步歌詞。打開就能用，不必登入，也不收集使用資料。

[**下載 Windows 版**](https://github.com/yuli103/lyrisle/releases/latest)

免費・Windows 10 1809 以上・支援 Spotify 桌面版，以及 Chrome 或 Edge 裡的 YouTube Music

</div>

<img src="images/industrial-fullscreen.png" alt="全螢幕歌詞，左邊是封面，右邊是逐字亮起的歌詞" width="100%">

## 逐字亮起，直書橫書都好讀

歌詞跟著歌聲一個字一個字亮起。日文歌自動用直書，其他語言用橫書，也可以自己選。換上折射玻璃質感，字會像玻璃一樣透出後面的桌面。

| 橫書 | 直書 |
|:---:|:---:|
| <img src="images/industrial-horizontal.png" alt="橫書" width="560"> | <img src="images/industrial-vertical.png" alt="直書" width="210"> |

## 靈動島，只留下這一句

按 `Ctrl+Alt+I`，歌詞就收到螢幕正上方，只顯示目前這句。滑鼠移上去才展開翻譯、下一句和按鈕。

| 平常 | 滑鼠移上去 |
|:---:|:---:|
| <img src="images/industrial-island-rest.png" alt="平常" width="400"> | <img src="images/industrial-island-open.png" alt="滑鼠移上去" width="400"> |

## 做別的事，也不會擋到你

鎖定後滑鼠會直接穿透歌詞，後面的視窗照常操作。要解鎖時，滑鼠在歌詞上停一下，再按出現的「解鎖」按鈕。想專心聽歌時，按 `Ctrl+Alt+F` 切換成全螢幕，旁邊還能放封面。

## 調成你喜歡的樣子

字體、顏色、質感和歌詞時間都能調整，改了馬上套用。字級直接在歌詞上調：按「字級」按鈕，整排按鈕會換成滑桿，小視窗、全螢幕和靈動島各自記住大小。部分歌曲有中文翻譯和羅馬拼音。介面有繁體中文、English 和日本語。

<img src="images/industrial-settings-zh.png" alt="設定視窗的外觀頁" width="440">

## 戰術介面

用角框、編號、斜紋、等高線和時間軸，把歌詞畫面做成終端機的樣子。時間軸上的每個刻度就是一句歌詞。設定視窗和選單也是同樣的風格。在設定的「外觀」→「風格」，可以改成歌詞簡潔、視窗透出桌面的液態玻璃；想讓歌詞和視窗用不同的風格，到同一頁的「更多設定」分開選。

<img src="images/industrial-tate.png" alt="全螢幕歌詞，封面有角框，下面是時間軸" width="100%">

## 戰術玻璃

同樣的編號、標籤和時間軸，換成圓角和模糊的玻璃，玻璃會染上專輯封面的顏色，只留一個黃色重點。目前這句比較大，越遠的句子越模糊。在設定的「外觀」→「風格」就能換上，系統匣的圖示也會跟著視窗的風格換。

<img src="images/soft-glass-fullscreen.png" alt="全螢幕的戰術玻璃，歌詞靠左，封面往外發光" width="100%">

| 小視窗 | 靈動島 |
|:---:|:---:|
| <img src="images/soft-glass-window.png" alt="小視窗的戰術玻璃" width="440"> | <img src="images/soft-glass-island.png" alt="靈動島的戰術玻璃" width="380"> |

<sub>畫面由程式直接繪製，使用的是示範歌曲、歌詞和背景。</sub>

## 開始使用

1. 到 [Releases](https://github.com/yuli103/lyrisle/releases/latest) 下載 `lyrisle_版本_x64-setup.exe`。
2. 執行安裝檔，選好語言後按「安裝」，裝好會自動開啟。
3. 用 Spotify 桌面版，或在 Chrome、Edge 的 YouTube Music 播歌，歌詞就會出現。

安裝檔沒有購買程式碼簽章憑證，Windows 可能會警告，按「其他資訊」→「仍要執行」。之後有新版本時，程式會詢問要不要更新。

## 快捷鍵與操作

| 動作 | 方式 |
|---|---|
| 移動 | 按住右鍵拖動，鎖定時也可以 |
| 分割畫面 | 用左鍵或右鍵把視窗拖到螢幕左右、角落或上緣 |
| 調整大小 | 拖四邊或四個角 |
| 全螢幕 | `Ctrl+Alt+F`，按 `Esc` 離開 |
| 靈動島 | `Ctrl+Alt+I` |
| 鎖定／解鎖 | `Ctrl+Alt+L`，或點系統匣圖示。解鎖也可以把滑鼠停在歌詞上，再按「解鎖」 |
| 顯示／隱藏 | `Ctrl+Alt+H` |
| 字放大／縮小 | 按歌詞上的「字級」按鈕再拖滑桿，或 `Ctrl+Alt+=`／`Ctrl+Alt+-` |
| 歌詞提前／延後 0.1 秒 | `Ctrl+Alt+.`／`Ctrl+Alt+,` |
| 更改語言 | 「設定」→「一般」→「語言」 |
| 其他設定 | 系統匣圖示按右鍵 →「設定」 |

表中的按鍵是預設值，可以在「設定」→「一般」→「更多設定」更改或關掉。

## 常見問題

**歌詞不對，或找不到歌詞？**

按「換歌詞」換下一份。都不對的話，在系統匣圖示按右鍵，選「換歌詞」，可以用歌名和歌手搜尋，或匯入自己的 LRC 檔。程式會記住每首歌的選擇。歌詞來自公開的歌詞庫，有些歌沒有收錄。

**YouTube Music 沒有出現歌詞？**

瀏覽器不會說明是哪個網站在播，所以程式把正方形封面當成歌曲，橫的當成一般影片，部分「音樂影片」因此會被略過。可以改播歌曲版本。

**玩遊戲時看不到歌詞？**

獨占式全螢幕的遊戲會蓋住歌詞，請在遊戲裡改成「無邊框視窗」。

**其他程式全螢幕時，靈動島按不到？**

這是刻意的，免得誤點後遊戲跳出全螢幕。點擊會直接穿到後面的程式，離開全螢幕就恢復。想讓歌詞自動隱藏的話，到設定的「一般」→「更多設定」，把「其他程式全螢幕時」改成「自動隱藏」。

**截圖拍不到歌詞？**

小視窗使用折射玻璃質感時，截圖、錄影和分享畫面都拍不到歌詞。改用一般質感或全螢幕就可以。

**以前裝的是「歌詞提詞器 Lyrics Teleprompter」？**

那是 Lyrisle 1.7.0 以前的名字。1.2.3 以後的版本會收到更新，更新後設定都會保留；更早的版本請重新下載安裝一次。

## 隱私

不需要登入，也不收集使用資料。程式只會連到：

- [LRCLIB](https://lrclib.net)：用歌名、歌手、專輯和長度查歌詞
- [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db)：下載逐字歌詞
- Apple 的公開音樂目錄（iTunes Search）：在瀏覽器播歌時，用歌名和歌手找清晰的封面
- GitHub：檢查和下載更新

設定存在 `%APPDATA%\dev.yl.lyrics-teleprompter`。

## 版本

[最新版本](https://github.com/yuli103/lyrisle/releases/latest)的說明列出了這一版的更新內容。1.8.0 以前的版本已封存，不再維護，安裝檔仍留在 [Releases](https://github.com/yuli103/lyrisle/releases)。

## 授權與聲明

Copyright (C) 2026 yuli103。原始碼以 [GNU GPL 3.0](LICENSE) 公開：可以自由使用、修改和散布，散布改作的版本時也要用同樣的授權公開原始碼。開發方式見 [CONTRIBUTING.md](CONTRIBUTING.md)，第三方內容的授權見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

- 歌詞來自 LRCLIB 和 AMLL TTML DB，著作權屬於原作者。
- 圖示來自 [Lucide](https://lucide.dev)（ISC 授權）。
- 內嵌字型來自 [Fontsource](https://fontsource.org)，都採用 SIL Open Font License 1.1，授權全文見 [FONTS.md](FONTS.md)。

這不是 Spotify 或 YouTube 的官方程式，與 Spotify 和 Google 沒有關係。
