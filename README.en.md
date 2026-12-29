[繁體中文](README.md) | **English** | [日本語](README.ja.md)

# Lyrisle

Synced Spotify lyrics that float on your Windows desktop. This repository hosts the installer and automatic updates. It does not contain the source code.

Up to version 1.7.0 the app was called Lyrics Teleprompter. Existing installations update to the new name automatically and keep their settings.

- Lights up each word as it is sung
- Japanese songs are set vertically and other languages horizontally, or you can choose
- Island mode: pinned to the top of the screen, showing only the current line until you hover over it
- Full-screen lyrics, with the album cover alongside if you like
- Chinese translations and romanization for some songs (translations are off by default outside Chinese)
- When locked, clicks pass through to the window behind
- Adjustable font, size, color, refractive glass effect and timing
- Christmas snow: it piles up, and a snowman is built as the song plays
- Interface in English, Japanese and Traditional Chinese

## Install

Download `lyrisle_<version>_x64-setup.exe` from [Releases](https://github.com/yuli103/lyrisle/releases/latest) and run it. Pick your language and click Install.

The installer is not code-signed, so Windows may show a warning. Click "More info", then "Run anyway". The app will ask you when a new version is available.

Requires Windows 10 version 1809 or later and the Spotify desktop app.

## Controls

| Action | How |
|---|---|
| Move | Drag with the right mouse button, even when locked |
| Resize | Drag the bottom-right corner |
| Full screen | `Ctrl+Alt+F`, `Esc` to leave |
| Island mode | `Ctrl+Alt+I` |
| Lock / unlock | `Ctrl+Alt+L`, or click the tray icon |
| Show / hide | `Ctrl+Alt+H` |
| Larger / smaller text | `Ctrl+Alt+=` / `Ctrl+Alt+-` |
| Lyrics 0.1 s earlier / later | `Ctrl+Alt+.` / `Ctrl+Alt+,` |
| Wrong lyrics | Click the change lyrics button to try the next match |
| Change language | Settings > Window > Language |
| Everything else | Right-click the tray icon and choose Settings |

## Network and privacy

There is no sign-in, and no usage data is collected. The app only connects to:

- [LRCLIB](https://lrclib.net), to look up lyrics by title, artist, album and duration
- [AMLL TTML DB](https://github.com/amll-dev/amll-ttml-db), to download word-by-word lyrics
- GitHub, to check for and download updates

Settings are stored in `%APPDATA%\dev.yl.lyrics-teleprompter`.

## Credits

- Lyrics come from LRCLIB and AMLL TTML DB. Copyright belongs to their respective owners.
- Icons are from [Lucide](https://lucide.dev) (ISC License).
- Bundled fonts are from [Fontsource](https://fontsource.org), all under the SIL Open Font License 1.1. See [FONTS.md](FONTS.md) for the full license texts.

This is not an official Spotify app and is not affiliated with Spotify.
