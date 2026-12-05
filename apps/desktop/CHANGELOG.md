# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Search has All, Songs and Videos chips, so results can list songs only, music videos only or both, and song rows say whether they are a song or a video.
- Install on the website's theme gallery opens Maple and downloads the newest version of that theme, ready to install.

### Changed

- The title bar changes with what you are doing: the sidebar runs to the top of the window, the open player puts its tabs and a close button in the bar, and Settings show a Done button and their own search.
- The like and dislike buttons in the YouTube Music player bar now sit beside the playback controls as a connected pair, and pop when you rate a song.

### Fixed

- A song whose download breaks halfway is picked up again from where it stopped, instead of being skipped.
- Playback waits for the network and carries on when it comes back, instead of stopping at the next song.
- Radio tries again when it cannot find more songs, and says so if it still cannot.
- Skipping and stopping respond at once while a song is still downloading.
- Dialogs take the keyboard, so Enter and Delete no longer act on the page behind them, and buttons can be reached with Tab.
- Escape closes an open menu without also leaving the page or the player.
- Text fields can undo and redo with Ctrl+Z and Ctrl+Y.
- Covers that failed to load try again by themselves.
- Uploads, Explore and History show what went wrong with a Retry button instead of looking empty.
- Opening a folder that cannot be opened now says so.
- Removing a music folder and resetting all shortcuts ask first.
- The sidebar can be shown and hidden with Ctrl+B.
- Seeking with the arrow keys works after clicking a song in a list.
- Scrobbles that fail while offline are kept and sent again with the next one, instead of being lost.
- Adding or removing a local folder while another is still being scanned no longer drops the first one.
- The install report is now opt-in: it is sent only when you tick its box, and cancelling a sign-in no longer sends it.
- Automatic updates find the macOS download again, and Windows updates install into the right place.
- Settings changed just before quitting are saved.

## [1.1.0] - 2026-11-26

### Added

- Settings > Discord > Disconnect when paused clears the status and disconnects from Discord once a track has stayed paused for the time you pick.
- The Discord status shows a play or pause image in its corner.
- Subscribe to artists from their page, from artist results in search and from the page of an album or song by a single artist. Artist menus show Subscribe in place of the heart.

### Changed

- Save in the expanded player's Up next opens the Add to playlist menu, so the queue can go into a playlist you have or a new one.

### Removed

- Sessions and their settings are hidden unless the build or the environment turns them on with `MAPLE_SESSIONS`.
- The Discord provider badge setting, since every track comes from YouTube Music.

### Fixed

- The expanded player's fullscreen button shows only while you point at the cover, and its tooltip says Fullscreen.

## [1.0.3] - 2026-11-26

### Changed

- Maple's links and notices point at its own repository.

## [1.0.2] - 2026-11-26

### Added

- Home opens with a time-of-day greeting and tiles for your favorites and what you played lately.
- A chip row at the top of Home narrows it to All, Local files or a YouTube Music mood such as Energize or Relax.
- In the expanded player, a click on the cover plays or pauses, a double click or the button in its corner opens the fullscreen player.
- The YouTube Music player bar's cover shows a fullscreen icon on hover and toggles the fullscreen player.
- Settings > Player bar > Progress bar style draws the seek bar as a thin line, the Material track or a wavy track that moves while music plays.
- Settings > Appearance offers Material Symbols Rounded as an icon set.
- The expanded player tints the whole window, and the Quiet bars open it with a click on the bar.
- Search sits in the middle of the title bar with YouTube suggestions and top results as you type. Ctrl+K or / focuses it from anywhere.
- Explore page with new releases, charts and moods and genres.
- The expanded player's Related tab shows songs, playlists and artists like the one playing.
- Music videos: turn them on in Settings > Playback, then switch Song | Video above the cover in the expanded player to watch a song's video while it plays (signed-in accounts, Windows and macOS).
- Library has pill tabs for playlists, songs, albums, artists, subscriptions and uploads, a source filter, and a separate On this computer page.

### Changed

- Quick picks on Home are columns of four songs that scroll sideways like the shelves, with play on the cover as you hover a row.
- The profile menu shows the active account and the current theme on the right of their rows instead of under the label.
- The account menu lists Account, History and Settings as rows, scales with the text size, keeps your name and Sign out in view and opens Theme and Switch account over the menu when there is no room beside it.
- The expanded player remembers whether its side panel is folded, across closing it and restarts.
- Tabs across the app are now pill chips.
- The settings sidebar opens the current group to its pages, lights the one you scrolled to and jumps to a page on a click; the sidebar button folds it to icons while in Settings.
- Settings takes over the sidebar with Account, Playback, Lyrics, Appearance, Integrations and Shortcuts, shows your Premium status, and the title-bar search becomes Search settings.
- The filter-the-page shortcut moved from / to Ctrl+Shift+F.
- Sliders have a thicker track with a bar handle and an end dot. The seek line on the YouTube Music bar stays thin until you point at it, then grows into the thick track and shows the time under the pointer.
- Checkboxes and radio buttons have bolder outlines, and switches show a small handle when off and a large one with a check when on.
- Settings entries with only a switch toggle from anywhere on the row, with a hover whose corners follow the card's.

- Renamed to Maple.
- First launch now walks through signing in to YouTube Music, adding local folders and confirming your account.
- Removing songs, albums, artists or playlists from your library, songs from a playlist, or plays from your history happens at once without asking. Undo on the toast puts them back.

### Fixed

- The expanded player's cover no longer flickers while the window is resized.
- Covers in rows, menus, the sidebar, Up next and search results round in step with the row around them, for every Corners choice.
- The YouTube Music bar no longer draws a border line under its progress bar.
- The title-bar search narrows to fit between a page's own title-bar buttons instead of running under them as the window shrinks.
- Playing a song further down Up next no longer adds the songs it skipped to the queue's History.
- With a light theme, the rest of the app no longer turns dark while the fullscreen player opens or closes.
- Repeat All starts a playlist over even when its last songs are unavailable, instead of stopping at the end.
- Music videos start sooner when you switch to Video partway through a song, buffer further ahead, and the Song | Video choice is remembered for later songs and after a restart.
- Reopening the expanded player shows the playing video at once instead of loading it again. Loading shows the cover under a see-through accent overlay with corners that follow your Corners setting, and a stalled video keeps its picture with only a small spinner over it.

[unreleased]: https://github.com/Venipa/maple/compare/v1.1.0...HEAD
[1.1.0]: https://github.com/Venipa/maple/compare/v1.0.3...v1.1.0
[1.0.3]: https://github.com/Venipa/maple/compare/v1.0.2...v1.0.3
[1.0.2]: https://github.com/Venipa/maple/releases/tag/v1.0.2
