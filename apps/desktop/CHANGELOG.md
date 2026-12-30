# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.8.0] - 2026-12-30

### Added
- A song's station comes in mixes, such as Discover, Deep cuts or a genre: pick one above Up next and the songs that follow change to it (#20).

### Fixed
- Clicking Home, or a link to any page that is already open behind the player, closes the player and shows it (#20).

## [1.7.1] - 2026-12-30

### Fixed
- Up and Down change the volume on pages without a list, in the expanded player and in Settings.
- Volume shortcuts with a modifier such as Ctrl also work after clicking a song in a list.
- Keys pressed in the expanded player no longer select, play or remove songs in the list behind it.
- Space and Escape keep working when the expanded player opens right after a click on a song.

## [1.7.0] - 2026-12-29

### Added
- Music videos play on Linux too.

### Fixed
- Maple stays signed in after a restart when YouTube omits the account header but still lists your account.

## [1.6.0] - 2026-12-29

### Added
- On Windows, Maple has a small setup of its own that installs, updates and removes it.
- Playlists hold songs from YouTube and files from your PC together, and "Add to playlist" lists all your own playlists.
- Songs in your YouTube playlists can be put in a new order.
- A playlist can move between YouTube Music and Maple alone at any time, with its songs, order, cover, pin and downloads.
- Files in a playlist can be uploaded to YouTube Music, so your phone plays them too.
- "Merge with playlist…" puts the songs of one playlist into another and deletes the old one once every song arrived.
- A playlist that is only in Maple works without a music folder.
- Every playlist of your own can be exported.

### Changed
- The download chip shows how far a large update is.
- The sign-in steps have flat buttons and the mark without a disc behind it.

### Fixed
- A song whose file Maple can't find stays in its playlist, dimmed.
- Undo brings back every copy of a song that was in a playlist more than once.
- The menu shows "Remove from playlist" and "Remove from history" for a single song.
- Adding many songs to a YouTube playlist is much faster.
- Maple says so when YouTube refuses a playlist change or leaves songs out.
- Removing a song that is in a YouTube playlist twice removes both.
- Songs you uploaded to YouTube Music are no longer swapped for a catalogue song.
- The title bar no longer leaves gaps for hidden buttons, and keeps its search field centred.
- Title bar buttons keep the same size, spacing and divider on every page and in the expanded player.

## [1.5.0] - 2026-12-19

### Added
- `maple dislike` prints or changes the dislike of the current song, and `maple current` shows it.

### Fixed
- Commands such as `maple pause` work on Windows instead of saying Maple is not running.
- Liking a disliked song, or the other way round, always leaves the last rating in place.

## [1.4.0] - 2026-12-19

### Added
- Videos with no song version, such as live recordings, play their picture in the expanded player.

### Changed
- Home opens with your last shelves right away while the new ones load.
- A video's picture starts sooner when its song was already lined up to play.

### Fixed
- A video no longer keeps loading after seeking or pausing in the middle of it.
- Videos on Windows show their picture sooner after seeking.
- Clicking a playing video plays or pauses it, like clicking the cover does.
- A video says there is no sound output instead of loading forever when the audio device cannot be opened.
- Sound plays on Linux systems where no other app has used PulseAudio yet.
- The title bar's warnings are readable on every theme.
- The Library tabs stay clear of the search bar when window chrome is translucent.

## [1.3.5] - 2026-12-19

### Fixed
- Add to playlist shows a spinner on the playlist being changed and disables the others until it is done.
- A song's right-click menu no longer grows with a long title or artist, and its cover follows the menu's corner.

## [1.3.4] - 2026-12-13

### Changed
- The player bar's buttons are round, with a bigger play button in the song's cover colour.
- With blur on, the expanded player lets the page show through, frosted.

## [1.3.3] - 2026-12-13

### Changed
- Contributors in Settings → About open their GitHub profile when clicked.

### Fixed
- Settings → About lists each contributor once.

## [1.3.2] - 2026-12-13

### Changed
- Settings → About credits Sonora, the project Maple is forked from.

### Fixed
- The Maple logo in Settings → About is sharp instead of jagged at the edges.

## [1.3.1] - 2026-12-12

### Fixed

- Maple no longer signs you out of YouTube Music when YouTube has a brief hiccup at startup

## [1.3.0] - 2026-12-10

### Added
- Better Lyrics and Unison, its community-voted lyrics, as lyrics sources in Settings → Lyrics sources.

### Changed
- A new renderer redraws only the parts of a page that changed.
- The search field in the title bar sits on a dark backdrop, so it reads over any page.

### Fixed
- Clicking the see-through title bar no longer clicks what scrolls under it.
- On Windows, spots no content covers no longer turn see-through while a blur is on screen.

## [1.2.6] - 2026-12-09

### Fixed
- Korean is fully translated, so no screen falls back to English.

## [1.2.5] - 2026-12-08

### Fixed
- YouTube Music playlists you collaborate on now show up in Add to playlist.
- YouTube Music Recaps open as playlists you saved, not as your own.

## [1.2.4] - 2026-12-07

### Added
- Immersive opens on the artwork alone; a switcher in its bottom right corner shows lyrics, up next or related beside it.

- Song shelves such as Quick picks have a Play all button.
- The Player bar settings page shows a live miniature of the bar that follows your choices.
- Immersive fills the window with the expanded player over the moving background and visualizer, with controls that hide while you watch. Turn it on with the button beside the player's chevron or F, and Escape steps back.
- Settings > Storage can move your played tracks to another drive or folder, showing the free space on each drive.

### Changed

- Settings fit any window size: on a narrower window the section list turns into icons, and on a narrow one settings fill the window with a list and a Back button.
- Shelves show only whole columns, and their arrows turn one full page at a time.
- Song lists drop their border and lines: rows are rounded, a hovered row shows play and a more button, and the playing row takes the cover's colour.
- Album and playlist pages open with a larger cover, the type, owner and year, and Play and Shuffle buttons, over a wash in the cover's colour.
- A song's right-click menu shows the song it acts on at the top, with its actions in short groups.
- The account menu is one column of even, slimmer rows: each quick setting shows its current value, then the account links.
- Toasts about a song show its cover, and toast cards are lightly frosted.
- The title bar's border is translucent, unless your theme sets its own colour.
- The dark layer under a see-through player bar is a little darker, so the controls read better over bright covers.
- Outside the Material 3 bar, like and dislike are plain thumbs beside the controls, and a thumb you turn on grows in.
- In the expanded player, "Playing from" sits at the left of the title bar, above the sidebar.
- Lists blur away under the see-through title bar once they are scrolled, with no dark band, and nothing covers them at their top; the sidebar over the expanded player does the same.
- Every haze, under the title bar, the settings header and Immersive's controls, now fades smoothly to nothing instead of ending in a visible line, and darkens towards the page or the cover's wash so the bar's controls stay readable over bright covers.
- A see-through player bar sits on a darker layer over pages, so its controls read better.
- The seek line along the player bar's top edge has square ends where it meets the window's edges.
- The left sidebar no longer opens on hover: drag its edge to fold or hide it, and a button in the title bar brings a hidden sidebar back.
- The Adaptive context menu setting says what it does: a song's menu leaves out the album or artist the row already shows.
- Now playing is now Immersive, a mode of the expanded player with the same cover and Up next, Lyrics and Related tabs. Its settings page is called Immersive.
- A file opened from a file manager opens the expanded player.

### Removed

- Now playing's own layout with its Artwork, Lyrics and Queue switcher, and the visualizer's Show in setting.

### Fixed
- Opening settings no longer closes the right sidebar.
- Blurs stacked over each other no longer glow too bright or show stripes, and the haze under the title bar no longer changes when you hover a card beneath it.
- Over the expanded player the sidebar's scrollbar can be grabbed, since its edge no longer resizes it there.
- Closing the expanded player no longer shifts its layout before it sinks away.
- "All settings" in the account menu sits by its icon instead of in the middle of the row.

- The quiet player's heart likes a song the same way the thumbs-up does: it takes back a dislike, and removing it only removes the like.
- The settings window keeps its size and stays centred whatever the page width setting.
- Settings opened from the account menu close on the first Escape.
- On Windows, window corners offer only the shapes Windows can draw (Square, Subtle and Rounded), so every choice changes the window.
- Opening settings over the expanded player keeps it open, and Escape closes settings first, then the player.
- The Autoplay switch in the expanded player's Up next is the size of the other small controls.

## [1.2.2] - 2026-12-07

### Changed

- The Material 3 player bar joins shuffle, previous, play, next and repeat into one Material 3 button group: a pressed button widens while its neighbours make room, and play, shuffle and repeat round into a pill while on.

### Fixed

- The Discord status shows the new song when you skip through several quickly, instead of keeping the old one until you pause.
- Escape closes what you opened last, one press at a time: the full-window video, fullscreen, the expanded player or settings. Leaving fullscreen no longer takes two presses when the expanded player was open behind it.

## [1.2.1] - 2026-12-06

### Added

- Linux gets an AppImage for x64 on the releases page, and it updates itself like the Windows and macOS apps.

### Fixed

- Installing a theme from the website, and the website links in Settings and on Discord, work again: the site is now at maple.youtube-music.app.

## [1.2.0] - 2026-12-06

### Added

- Clicking the cover in the expanded player shows a play or pause badge that fades away.
- Home refreshes itself once its feed is half an hour old, without the page jumping while you look at it.
- Search has All, Songs and Videos chips, so results can list songs only, music videos only or both, and song rows say whether they are a song or a video.
- The YouTube Music player bar has four layouts in Settings: YouTube Music 2026, YouTube Music 2025 (controls first), Floating (a rounded bar clear of the window's edges) and Material 3.
- Settings have a new look: every page listed down the side under its group, accent section labels, rows as connected tiles with no lines between them, and Material-style switches, pickers and buttons. Clickable rows light up to their edges and press in.
- While Settings are open, the title bar's buttons rest and only the window controls answer.
- Settings open in a dialog over the page you were on, with their own groups and search: a centred dialog with Page width set to Centered, nearly the whole window with Wide. Esc, the close button or a click outside takes you back.
- The account menu is a control centre: switch accounts in one click and flip the player style, equalizer and lyrics from tiles, with your theme, output and Sessions one click away.
- A ⋯ button at the end of the YouTube Music player bar opens Up next, Lyrics, Related, Sessions, the equalizer and the sound settings.
- Install on the website's theme gallery opens Maple and downloads the newest version of that theme, ready to install.
- Each quick tile in the account menu shows an arrow on hover that opens its own page of Settings.
- With no music folders yet, the Account page explains what On this computer does, with an Add folder button.

### Changed

- The sidebar toggle is gone: rest the pointer on the icon sidebar to open the full one, and click its empty space to keep it open or fold it again. A closed sidebar comes back as icons when the pointer reaches the window's left edge.
- Maple has a new icon: a line-drawn cat in coral on cream.
- Refresh in the title bar shows only while Shift is held, and lines up with the sidebar's items.
- Each music folder in Settings shows its own scan progress, a percent and a ring, and a check once it is done.
- The Settings backdrop covers the title bar too; the window controls stay above it, and the bar still drags the window.
- Back and forward sit at the left of the title bar on Windows and Linux with refresh at the sidebar's edge, stay muted until hovered, and step aside while Settings are open.
- Your account picture stays in the title bar in settings and over the expanded player, and Settings shows the layouts of the chosen player style, with YouTube Music 2026 for the YouTube Music player.
- The expanded player sinks away when it closes, and the title bar is shaded like the player bar.
- With the see-through player bar on, pages and the sidebar scroll up under the title bar, which blurs them away like the top of Settings.
- A see-through player bar is darker, so it reads over bright pages too.
- The expanded player's Up next, Lyrics and Related tabs sit at the top of its side column, the sidebar shows as icons over it (Ctrl+B hides it), and the player bar is darker there so it reads over bright covers.
- The title bar changes with what you are doing: the sidebar runs to the top of the window, the open player puts its tabs and a close button in the bar, and Settings show a Done button and their own search.
- The YouTube Music player bar's play button takes the colour of the cover; in the Material 3 layout it rounds into a circle while a song plays.
- The like and dislike buttons in the YouTube Music player bar now sit beside the playback controls as a connected pair, and pop when you rate a song.
- The Account page shows your profile, your other accounts and Add account as one group, and each music folder as its own tile with Open, Rescan and Remove in its menu.
- A new version shows as an Update chip in the title bar instead of a card over the sidebar; it opens the offer with one action and Later, shows the download, then Restart to update. Missing system requirements show there too.
- The haze under the see-through title bar fades evenly into the page instead of reading as a band.

### Fixed

- Music videos show their picture again after YouTube changed its player, and songs no longer wait about five seconds to start while it is broken.
- The haze at the top of Settings only shows once the page has scrolled under it.
- Moving to another page in Settings no longer flashes the top of its tab or shows its rows squeezed for a moment.
- Signing in from Add account opens the YouTube Music sign-in at once instead of asking again how to sign in.
- The YouTube Music layout previews in Player settings show the bar at the bottom, where it really sits.
- The frosted title bar lines up with the sidebar, without a light seam along its bottom, and leaves the expanded player's colours clear.
- Escape closes the expanded player right after Maple starts, and its tabs no longer shift when you switch them.
- Opening search no longer blurs the player bar, and the empty search shows what you can search for.
- The sidebar's icons and covers stay in place when it folds to icons, as it does when the expanded player opens.
- The sidebar over the expanded player keeps the music pages, even with settings open behind it.
- Escape closes the expanded player even when a song list is open behind it.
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