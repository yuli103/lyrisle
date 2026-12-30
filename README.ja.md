[English](README.md) | [繁體中文](README.zh-TW.md) | **日本語**

<div align="center">

<img src="images/app-icon.png" alt="Lyrisle" width="96">

# Lyrisle（詞島）

**歌詞がデスクトップに浮かび、歌に合わせて光ります。**

Windows で Spotify と YouTube Music の歌詞を曲に合わせて表示するアプリです。開くだけで使えます。ログインは不要で、利用データも収集しません。

[**Windows 版をダウンロード**](https://github.com/yuli103/lyrisle/releases/latest)

無料・Windows 10 バージョン 1809 以降・Spotify のデスクトップアプリ、または Chrome や Edge の YouTube Music に対応

</div>

<img src="images/industrial-fullscreen.png" alt="全画面の歌詞。左にジャケット、右に順に光る歌詞" width="100%">

## 一文字ずつ光る、縦書きと横書き

歌っているところまで、文字が順に光ります。日本語の曲は縦書き、ほかの言語は横書きで表示し、自分で選ぶこともできます。屈折ガラスにすると、文字の向こうにデスクトップが透けて見えます。

| 横書き | 縦書き |
|:---:|:---:|
| <img src="images/industrial-horizontal.png" alt="横書き" width="560"> | <img src="images/industrial-vertical.png" alt="縦書き" width="210"> |

## アイランド表示で、今の一行だけ

`Ctrl+Alt+I` を押すと、歌詞が画面の上端中央に収まり、今の一行だけを表示します。マウスを乗せると、翻訳、次の行、ボタンが現れます。

| ふだん | マウスを乗せたとき |
|:---:|:---:|
| <img src="images/industrial-island-rest.png" alt="ふだん" width="400"> | <img src="images/industrial-island-open.png" alt="マウスを乗せたとき" width="400"> |

## 作業のじゃまをしません

ロック中はクリックが後ろのウィンドウに届きます。じっくり聴きたいときは `Ctrl+Alt+F` で全画面に。横にジャケットを並べることもできます。

## 好みに合わせて調整

フォント、文字サイズ、色、質感、歌詞のタイミングを変えられ、すぐに反映されます。一部の曲では中国語訳とローマ字も表示できます（中国語訳は、日本語表示では最初はオフです）。画面表示は日本語、English、繁體中文に対応しています。

<img src="images/industrial-settings-ja.png" alt="設定の外観ページ" width="440">

## タクティカル表示

枠、番号、斜線、等高線、タイムラインで、歌詞の画面を端末のように見せます。タイムラインの目盛りは、一つひとつが歌詞の一行です。設定やメニューも同じ見た目です。設定の「外観」で、歌詞はシンプルな表示に、ほかの画面はデスクトップが透けるリキッドガラスに変えられます。

<img src="images/industrial-tate.png" alt="枠付きのジャケットとタイムラインを表示した全画面の歌詞" width="100%">

## タクティカルグラス

同じ番号、ラベル、タイムラインを、角の丸いぼかしガラスに載せました。ガラスはジャケットの色に染まり、アクセントは黄色ひとつだけです。今の行は大きく、離れた行ほどぼやけます。設定の「外観」で選べます。通知領域のアイコンも、ウィンドウのスタイルに合わせて変わります。

<img src="images/soft-glass-fullscreen.png" alt="全画面のタクティカルグラス。歌詞は左揃えで、ジャケットが光る" width="100%">

| ウィンドウ | アイランド |
|:---:|:---:|
| <img src="images/soft-glass-window.png" alt="ウィンドウのタクティカルグラス" width="440"> | <img src="images/soft-glass-island.png" alt="アイランド表示のタクティカルグラス" width="380"> |

<sub>画像はアプリが描画したもので、デモ用の曲、歌詞、背景を使っています。</sub>

## はじめかた

1. [Releases](https://github.com/yuli103/lyrisle/releases/latest) から `lyrisle_<バージョン>_x64-setup.exe` をダウンロードします。
2. 実行して言語を選び、「インストール」を押します。終わると自動で開きます。
3. Spotify のデスクトップアプリ、または Chrome や Edge の YouTube Music で曲を再生すると、歌詞が表示されます。

インストーラーにはコード署名がないため、Windows の警告が出ることがあります。「詳細情報」→「実行」を押してください。新しいバージョンが出ると、更新するかどうかをアプリが確認します。

## ショートカットと操作

| 操作 | 方法 |
|---|---|
| 移動 | 右ボタンでドラッグ（ロック中も可） |
| サイズ変更 | 右下の角をドラッグ |
| 全画面 | `Ctrl+Alt+F`、終了は `Esc` |
| アイランド表示 | `Ctrl+Alt+I` |
| ロック／解除 | `Ctrl+Alt+L`、または通知領域のアイコンをクリック |
| 表示／非表示 | `Ctrl+Alt+H` |
| 文字を大きく／小さく | `Ctrl+Alt+=`／`Ctrl+Alt+-` |
| 歌詞を 0.1 秒早く／遅く | `Ctrl+Alt+.`／`Ctrl+Alt+,` |
| 言語の変更 | 「設定」→「ウィンドウ」→「言語」 |
| そのほかの設定 | 通知領域のアイコンを右クリック →「設定」 |

## よくある質問

**歌詞が違う、または見つからない**

「歌詞を変更」ボタンを押すと次の候補に変わります。どれも合わないときは、通知領域のアイコンを右クリックして「歌詞を探す／読み込む」を選ぶと、曲名とアーティストで検索したり、手持ちの LRC ファイルを読み込んだりできます。選択は曲ごとに記憶します。歌詞は公開データベースから取得しているため、登録されていない曲もあります。

**YouTube Music で歌詞が出ない**

ブラウザーはどのサイトの再生かを知らせないため、正方形のジャケットを曲、横長の画像を一般の動画とみなしています。そのため一部のミュージックビデオは対象外になります。曲のバージョンで再生してみてください。

**ゲーム中に歌詞が見えない**

排他的全画面のゲームは歌詞を覆ってしまいます。ゲーム側で「ボーダーレスウィンドウ」に切り替えてください。

**スクリーンショットに歌詞が写らない**

小さいウィンドウで屈折ガラスを使っていると、スクリーンショット、録画、画面共有に歌詞が写りません。標準の質感か全画面表示を使ってください。

**「Lyrics Teleprompter」をインストールしている**

Lyrisle の 1.7.0 までの名前です。1.2.3 以降には更新が届き、設定もそのまま引き継がれます。それより古い場合は、一度ダウンロードしてインストールし直してください。

## プライバシー

ログインは不要で、利用データも収集しません。接続先は次の 4 つだけです。

- [LRCLIB](https://lrclib.net)：曲名、アーティスト、アルバム、長さで歌詞を検索
- [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db)：単語ごとの歌詞をダウンロード
- Apple の公開音楽カタログ（iTunes Search）：ブラウザーで曲を再生したとき、曲名とアーティストで鮮明なジャケットを検索
- GitHub：更新の確認とダウンロード

設定は `%APPDATA%\dev.yl.lyrics-teleprompter` に保存されます。

## バージョン

新しい内容は[最新リリース](https://github.com/yuli103/lyrisle/releases/latest)をご覧ください。1.8.0 までのバージョンはアーカイブ済みで、今後の修正はありません。インストーラーは [Releases](https://github.com/yuli103/lyrisle/releases) に残しています。

## ライセンスと注意事項

Copyright (C) 2026 yuli103。ソースコードは [GNU GPL 3.0](LICENSE) で公開しています。自由に使用、改変、再配布できますが、改変版を配布するときは同じライセンスでソースコードを公開する必要があります。開発方法は [CONTRIBUTING.md](CONTRIBUTING.md)（英語）、第三者のライセンスは [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) をご覧ください。

- 歌詞は LRCLIB と AMLL TTML DB から取得しています。著作権はそれぞれの権利者に帰属します。
- アイコンは [Lucide](https://lucide.dev)（ISC ライセンス）のものです。
- 同梱フォントは [Fontsource](https://fontsource.org) のもので、すべて SIL Open Font License 1.1 です。ライセンス全文は [FONTS.md](FONTS.md) をご覧ください。

Spotify や YouTube の公式アプリではなく、Spotify、Google とは関係ありません。
