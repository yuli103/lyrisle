**English** | [繁體中文](README.zh-TW.md) | [日本語](README.ja.md)

<div align="center">

<img src="images/app-icon.png" alt="Lyrisle" width="96">

# Lyrisle

**Lyrics that float on your desktop and light up as they are sung.**

Synced lyrics for Spotify and YouTube Music on Windows. Open it and play a song. There is no sign-in, and no usage data is collected.

[**Download for Windows**](https://github.com/yuli103/lyrisle/releases/latest)

Free · Windows 10 version 1809 or later · Works with the Spotify desktop app, or YouTube Music in Chrome or Edge

</div>

<img src="images/industrial-fullscreen.png" alt="Full-screen lyrics with the cover on the left and words lighting up on the right" width="100%">

## Word by word, in either direction

Each word lights up as it is sung. Japanese songs are set vertically and other languages horizontally, or you can choose. Switch to refractive glass and the desktop shows through the letters.

| Horizontal | Vertical |
|:---:|:---:|
| <img src="images/industrial-horizontal.png" alt="Horizontal" width="560"> | <img src="images/industrial-vertical.png" alt="Vertical" width="210"> |

## Island mode keeps just this line

Press `Ctrl+Alt+I` to tuck the lyrics into the top of the screen, showing only the current line. Hover over it for the translation, the next line and the controls.

| At rest | On hover |
|:---:|:---:|
| <img src="images/industrial-island-rest.png" alt="At rest" width="400"> | <img src="images/industrial-island-open.png" alt="On hover" width="400"> |

## Stays out of your way

Lock the lyrics and clicks pass straight through to the window behind. To unlock, rest the mouse on the lyrics for a moment and click the Unlock button that appears. When you want to sit back and listen, press `Ctrl+Alt+F` for full screen, with the album cover alongside if you like.

## Make it yours

Adjust the font, color, material and timing, and see each change right away. Set the text size right on the lyrics: the text size button turns the row of buttons into a slider, and the window, full screen and the island each remember their own size. Some songs have Chinese translations and romanization (translations are off by default outside Chinese). The interface is available in English, Japanese and Traditional Chinese.

<img src="images/industrial-settings-en.png" alt="The Appearance page in Settings" width="440">

## A tactical look

Frames, track numbers, hazard stripes, contour lines and a timeline give the lyrics the feel of a field terminal. Every mark on the timeline is a line of the song. Settings and menus share the same style. Under Style on the Appearance page in Settings, you can switch to plain lyrics with liquid glass windows that let the desktop show through. To give lyrics and windows different styles, open More settings on the same page.

<img src="images/industrial-tate.png" alt="Full-screen lyrics with a framed cover, a track number and a timeline" width="100%">

## Tactical glass

The same numbers, labels and timeline on rounded, blurred glass that takes on the color of the album cover, with a single yellow accent. The current line is larger, and lines further away fade into a blur. Pick it under Style on the Appearance page in Settings. The tray icon changes with the style you choose for windows.

<img src="images/soft-glass-fullscreen.png" alt="Tactical glass in full screen, with left-aligned lyrics and a glowing cover" width="100%">

| Window | Island |
|:---:|:---:|
| <img src="images/soft-glass-window.png" alt="Tactical glass in a window" width="440"> | <img src="images/soft-glass-island.png" alt="Tactical glass in island mode" width="380"> |

<sub>Images are drawn by the app itself, using a demo song, lyrics and background.</sub>

## Get started

1. Download `lyrisle_<version>_x64-setup.exe` from [Releases](https://github.com/yuli103/lyrisle/releases/latest).
2. Run it, pick your language and click Install. The app opens when it is done.
3. Play a song in the Spotify desktop app, or on YouTube Music in Chrome or Edge, and the lyrics appear.

The installer is not code-signed, so Windows may show a warning. Click "More info", then "Run anyway". The app will ask you when a new version is available.

## Shortcuts and controls

| Action | How |
|---|---|
| Move | Drag with the right mouse button, even when locked |
| Split the screen | Drag the window with either mouse button to the left or right side, a corner or the top of the screen |
| Resize | Drag any side or corner |
| Full screen | `Ctrl+Alt+F`, `Esc` to leave |
| Island mode | `Ctrl+Alt+I` |
| Lock / unlock | `Ctrl+Alt+L`, or click the tray icon. To unlock, you can also rest the mouse on the lyrics and click Unlock |
| Show / hide | `Ctrl+Alt+H` |
| Larger / smaller text | Click the text size button on the lyrics and drag the slider, or press `Ctrl+Alt+=` / `Ctrl+Alt+-` |
| Lyrics 0.1 s earlier / later | `Ctrl+Alt+.` / `Ctrl+Alt+,` |
| Change language | Settings > General > Language |
| Everything else | Right-click the tray icon and choose Settings |

These are the default keys. You can change them or turn them off in Settings > General > More settings.

## Questions

**The lyrics are wrong or missing.**

Click the change lyrics button to try the next match. If none of them fit, right-click the tray icon and choose "Change lyrics" to search by title and artist, or to import your own LRC file. The app remembers your choice for each song. Lyrics come from public databases, and some songs are not in them.

**Lyrics don't appear for YouTube Music.**

Browsers do not say which site is playing, so the app treats square covers as songs and wide ones as ordinary videos. Some music videos are skipped for this reason. Try the song version instead.

**I can't see the lyrics over a game.**

Games in exclusive full screen cover the lyrics. Switch the game to borderless window mode.

**The island does not respond while another app is in full screen.**

This is on purpose, so a stray click cannot pull you out of a game. Clicks go straight to the app behind, and the island works again when you leave full screen. To hide the lyrics instead, open Settings, go to General, then More settings, and set Full-screen apps to Hide.

**The lyrics are missing from my screenshot.**

With refractive glass, the small window does not appear in screenshots, recordings or screen sharing. Use the plain material or full screen instead.

**I have an app called Lyrics Teleprompter.**

That was Lyrisle's name up to version 1.7.0. Version 1.2.3 and later will offer the update and keep your settings. For anything older, download and install Lyrisle once.

## Privacy

There is no sign-in, and no usage data is collected. The app only connects to:

- [LRCLIB](https://lrclib.net), to look up lyrics by title, artist, album and duration
- [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db), to download word-by-word lyrics
- Apple's public music catalog (iTunes Search), to find a sharp cover by title and artist when a song plays in a browser
- GitHub, to check for and download updates

Settings are stored in `%APPDATA%\dev.yl.lyrics-teleprompter`.

## Versions

See the [latest release](https://github.com/yuli103/lyrisle/releases/latest) for what's new. Versions up to 1.8.0 are archived and no longer maintained. Their installers remain in [Releases](https://github.com/yuli103/lyrisle/releases).

## Credits and notices

Copyright (C) 2026 yuli103. The source code is available under the [GNU GPL 3.0](LICENSE): you may use, modify and share it, and if you distribute a modified version you must publish its source under the same license. See [CONTRIBUTING.md](CONTRIBUTING.md) for development and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party licenses.

- Lyrics come from LRCLIB and AMLL TTML DB. Copyright belongs to their respective owners.
- Icons are from [Lucide](https://lucide.dev) (ISC License).
- Bundled fonts are from [Fontsource](https://fontsource.org), all under the SIL Open Font License 1.1. See [FONTS.md](FONTS.md) for the full license texts.

This is not an official Spotify or YouTube app and is not affiliated with Spotify or Google.
