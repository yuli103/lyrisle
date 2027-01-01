# Changelog

English notes start with the first version that has an English interface. Earlier versions are in CHANGELOG.md.

## Unreleased

- Fixed games in exclusive full screen, such as League of Legends, dropping out of full screen on their own. Lyrisle no longer moves itself back on top every second while a game covers it. Lyrics stay hidden behind these games, so switch the game to borderless window mode to see them.
- While another app is in full screen, clicks now pass straight through the island without locking it first. It works normally again when you leave full screen. Clicking the island no longer takes focus from the window you are using.

## 2.3.1

- Text size is now set right on the lyrics. The window, full screen, and the island each have a text size button that turns the row of buttons into a slider, with changes shown as you drag. Each one remembers its own size. The three size sliders in Settings are gone; `Ctrl+Alt+=` and `Ctrl+Alt+-` work as before.
- Text in the small window grows and shrinks with the window. The first time you open this version, it looks the same size as before.
- Translations and romanization now use the same size everywhere, small labels such as NOW PLAYING are larger, and the full-screen buttons grow with the screen.
- Settings went from five pages to four. The lyrics and window styles are now one Style option, and you can still pick them separately under More settings. The three color sliders appear only after you choose Custom. Shortcuts moved to General, under More settings. Everything you changed before is kept.
- Changing, searching again, and finding or importing lyrics in the tray menu are now one Change lyrics window. The button on the lyrics still moves to the next match with one click.
- When a vertical window gets narrow, its buttons wrap into several rows instead of disappearing.
- You no longer have to go to the tray to unlock: rest the mouse on the window or the island for a moment and an Unlock button appears. Only the button takes clicks, everything else still passes through, and it goes away after a few seconds if you leave it alone.
- Fixed overlapping text in the window. Long lyrics no longer run into the time and line number at the bottom of a horizontal window, and the arrow that folds the cover no longer covers the labels at the top of a vertical one.

## 2.3.0

- The Settings window is simpler. Each page lists the common settings first and keeps the rest under More settings, with shorter notes. Window and About are now one page called General, and the two cover switches are now one Album cover setting under Appearance. Every setting is still there and keeps its value.
- You can now change the keyboard shortcuts. On the new Shortcuts page in Settings, click one and press the new keys, use × to turn it off, or restore all the defaults. Shortcuts used by another app are marked. Menus and button tips show the new keys.
- The window and the island now show fewer buttons: change lyrics, settings, island (or back to the window), full screen and lock. You can bring back the text size, timing and font buttons, or remove others, in Settings under Appearance, Buttons. Full screen keeps all of its buttons.
- The window can now share the screen like any other window. Drag it with either mouse button to the left or right side, a corner or the top of the screen to snap it; dragging with the left button also shows the Windows preview. Drag it out to get the old size back. It stays in its half when the song changes, and when you come back from full screen or the island.
- Resize the window from any side or corner, not only the bottom right.

## 2.2.0

- The tactical look picks up an industrial style: yellow and black hazard bars, the line number on a white plate, and a yellow mark in the lower right corner. Full screen and large windows also show contour lines that differ for every song. Button icons now have square corners.
- New app icon: a one-color industrial label with a large music note. The tray and taskbar sizes are drawn separately, so they stay clear when small.
- New third style, Tactical glass: the numbers, labels and timeline of the tactical look on rounded, blurred glass that takes on the color of the album cover, with one yellow accent. Lyrics are left-aligned, the current line is larger, and lines further away are blurred. Pick it in Settings under Appearance, separately for the lyrics and for windows and menus. Tactical and liquid glass stay as they are. The tray icon also comes in three versions and follows the style of windows and menus.

## 2.1.0

- The tactical look goes further, and the island, the window and full screen now share one design: a status label, a track number, corner marks, a timeline with a tick for every line, and an arrow and slashes on the current line. New cells show how far the current line has gone. The island now has cut or square corners, and a row of labels when it opens. Smaller windows show fewer marks.
- When entering or leaving full screen, the background no longer runs ahead of its frame. Lyrics, the song title and the cover frame now move straight to their new places instead of showing twice on the way.

## 2.0.2

- New tactical look: frames, numbers, hazard stripes and a timeline mark the song and the current line, and Settings, the tray menu, update cards and the installer share the same style. It is on by default. In Settings under Appearance, you can switch the lyrics back to a plain look and the windows back to liquid glass, separately.
- New Tactical font: angular letters and numbers with chamfered corners, paired with a crisp bold sans for Chinese and Japanese. It is the default with the tactical look, and windows, menus and labels use it too. A lyrics font you chose yourself stays as it is.
- Removed Christmas snow.
- Covers from YouTube Music are now sharp. Browsers only provide a small image, so the app looks up the title and artist in Apple's public music catalog to find a larger copy of the same cover. If there is no match, the small one stays.
- When lyrics are missing or wrong, you can search for them yourself. Open Find or import lyrics from the tray menu or the Lyrics page in Settings. The one you pick is used right away and remembered for that song.
- You can import your own LRC files. When two lines share a time, the second is treated as the translation.
- The installer now includes the full license texts of the Rust packages it uses, in the `licenses` folder where the app is installed.
- Entering and leaving full screen no longer drops frames, and starts more gently.
- When the island opens, its buttons wait for the border to grow before they appear.

## 2.0.1

- Early support for YouTube Music: songs played in Chrome or Edge now show lyrics too. Browsers do not say which site is playing, so the app goes by the cover: square covers count as songs and wide ones as ordinary videos. Some music videos will not show lyrics, and other sites with square covers might.
- Fixed flickering when switching between the small window, island mode and full screen, and when the song changes.
- With refractive glass, text now fades to the plain style while switching instead of changing abruptly.

## 2.0.0

- The first official release of Lyrisle. It works the same as 1.8.0, and future updates build on this version.
- The project page on GitHub is now a product guide with pictures of the app, steps to get started and answers to common questions.
- If you are updating from 1.7.0 or earlier, the app takes its new name, Lyrisle, and keeps your settings. If you pinned it to the taskbar or set its tray icon to always show, you need to do that once more.

## 1.8.0

- The interface is now available in English, Japanese and Traditional Chinese. Choose one when you install, or change it any time in Settings under Window. By default it follows your Windows display language.
- Settings, update cards and the installer are now black, gray and white liquid glass that lets the desktop show through. Lyrics keep the color you chose. These windows do not appear in screenshots.
- The tray menu has the same look, with shortcuts lined up on the right, and works with the arrow keys.
- Settings now opens in the bottom-right corner of the screen. You can still drag it elsewhere.
- The app is now called Lyrisle. Updating replaces the version with the old name and keeps your settings, install drive and automatic start.
- If you pinned the app to the taskbar or set its tray icon to always show, you need to do that once more after updating.
