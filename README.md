<div align="center">

<img src="apps/desktop/.github/readme-icon.svg" alt="" width="96" height="96">

# Maple

**A native YouTube Music client for your desktop.**<br>
Your library, your playlists and the music on your disk, in one fast app.<br>
A YouTube Music–focused fork of [Sonora](https://github.com/sonorahq/sonora).

[![Release](https://img.shields.io/github/v/release/Venipa/maple?style=flat-square&label=release&color=e2483f)](https://github.com/Venipa/maple/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Venipa/maple/total?style=flat-square&color=e2483f)](https://github.com/Venipa/maple/releases)
[![License](https://img.shields.io/badge/license-GPL--3.0-e2483f?style=flat-square)](apps/desktop/COPYING)
![Platforms](https://img.shields.io/badge/Windows%20·%20macOS%20·%20Linux-555?style=flat-square)

[**Download**](https://github.com/Venipa/maple/releases/latest) &nbsp;·&nbsp;
[Website](https://maple.youtube-music.app) &nbsp;·&nbsp;
[Themes](https://maple.youtube-music.app/themes) &nbsp;·&nbsp;
[Changelog](apps/desktop/CHANGELOG.md)

<br>

<img src=".github/screenshots/home.png" alt="Maple's Home page, with quick picks, your library and the player bar" width="100%">

<br>

<img width="720px" alt="image" src="https://github.com/user-attachments/assets/2d431e03-61ab-456a-a474-fddd007fa8c1" />

</div>

<br>

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Native, not a web page</h3>
      Written in Rust and drawn on the GPU with GPUI, the UI framework behind Zed. No Electron, no browser tab.
    </td>
    <td width="50%" valign="top">
      <h3>Streams and local files</h3>
      YouTube Music and the folders on your computer share one library, one queue and one search.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>Lyrics that follow along</h3>
      Synced lyrics from several sources, scrolling with the song in the player or beside it.
    </td>
    <td valign="top">
      <h3>Made to be yours</h3>
      Themes from the gallery, colours taken from the cover, five icon sets and four player bar layouts.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>Sounds right</h3>
      Gapless playback, loudness normalisation, an equalizer and your choice of output.
    </td>
    <td valign="top">
      <h3>Plays well with others</h3>
      Discord status, scrobbling, Sessions to listen together, and 18 languages.
    </td>
  </tr>
</table>

<br>

<div align="center">
  <img src=".github/screenshots/player.png" alt="The expanded player, with the cover, the song and video switch and Up next" width="49%">
  <img src=".github/screenshots/lyrics.png" alt="The expanded player's Lyrics tab, with the sung line lit and the rest blurred" width="49%">
</div>

<div align="center">
  <img src=".github/screenshots/library.png" alt="The library's Subscriptions tab, with the artists you follow" width="49%">
  <img src=".github/screenshots/history.png" alt="History, listing the songs played most recently" width="49%">
</div>

<img src=".github/screenshots/settings.png" alt="Settings open on Player, with the four player bar layouts" width="100%">

<p align="center">
  <img src=".github/screenshots/account-menu.png" alt="The account menu: switch accounts, and quick tiles for player style, theme, equalizer, lyrics and output" width="60%">
</p>

## Install

| Platform | Get it |
| --- | --- |
| **Windows** | [`Maple-Setup.exe`](https://github.com/Venipa/maple/releases/latest) or the portable `maple-<version>-windows-x64.exe` |
| **macOS** (Apple silicon) | [`maple-<version>-macos-arm64.dmg`](https://github.com/Venipa/maple/releases/latest) |
| **Linux** (x64) | [`maple-<version>-x86_64.AppImage`](https://github.com/Venipa/maple/releases/latest) |

Maple updates itself when a new version is out.

### Linux

Make the AppImage executable (`chmod +x maple-*.AppImage`) and run it. Keep it in a folder you can
write to, so Maple can update it. Install these beside it:

- `webkit2gtk-4.1` to sign in to YouTube Music in a browser window. Without it, paste your cookies instead.
- `pipewire-alsa` (or `pulseaudio-alsa` on PulseAudio), so ALSA can reach your sound server.

## Build from source

```sh
cd apps/desktop
cargo run --release --locked --package maple
```

[CONTRIBUTING](apps/desktop/CONTRIBUTING.md) explains how to send a change.

> [!IMPORTANT]
> **Maple is not a piracy tool.** It plays what your account can play. It will not export
> decrypted streams, DRM licences or content keys, turn protected streams into files, or get
> around a subscription. Features for ripping or sharing protected content are out of scope.

## Translations

<details>
<summary>18 languages, help welcome</summary>

<!-- i18n:start -->

| Language | Translated | Coverage |
| --- | --- | --- |
| English (`en-US`) | 1352/1352 | 100% |
| Deutsch (`de`) | 894/1352 | 66% |
| Español (`es`) | 892/1352 | 66% |
| Français (`fr`) | 893/1352 | 66% |
| Italiano (`it`) | 892/1352 | 66% |
| Bahasa Indonesia (`id`) | 1119/1352 | 83% |
| 日本語 (`ja`) | 892/1352 | 66% |
| 한국어 (`ko`) | 1352/1352 | 100% |
| Русский (`ru`) | 942/1352 | 70% |
| Українська (`uk`) | 893/1352 | 66% |
| Polski (`pl`) | 893/1352 | 66% |
| Čeština (`cs`) | 893/1352 | 66% |
| Português (Brasil) (`pt-BR`) | 892/1352 | 66% |
| Português (Portugal) (`pt-PT`) | 892/1352 | 66% |
| 简体中文 (`zh-CN`) | 892/1352 | 66% |
| Türkçe (`tr`) | 1125/1352 | 83% |
| Shqip (`sq`) | 893/1352 | 66% |
| Tiếng Việt (`vi`) | 1057/1352 | 78% |

<!-- i18n:end -->

</details>

## Star history

<a href="https://www.star-history.com/?repos=Venipa%2Fmaple&type=date&legend=top-left">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=Venipa/maple&type=date&theme=dark&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=Venipa/maple&type=date&legend=top-left" />
   <img alt="Star history chart" src="https://api.star-history.com/chart?repos=Venipa/maple&type=date&legend=top-left" />
 </picture>
</a>

## Credits

- Maple is a YouTube Music–focused fork of [Sonora](https://github.com/sonorahq/sonora), by the Sonora contributors.
- [gpui-fast](https://github.com/longbridge/gpui-fast) is the GPUI fork that Maple's `gpui` is built on.
- [Zed](https://github.com/zed-industries/zed) gives Maple `gpui`, its native Rust UI framework.
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) inspired some of the YouTube handling in [ytmusic-rs](packages/ytmusic-rs).

## License

Copyright (C) 2026 Sonora Contributors<br>
Copyright (C) 2026 Maple Contributors

Maple is a YouTube Music–focused fork of [Sonora](https://github.com/sonorahq/sonora) and is free software under the
[GNU General Public License version 3 or later](apps/desktop/COPYING). It is an unofficial client and
is not affiliated with, endorsed by, or sponsored by Google or YouTube.

The app embeds the [Inter](https://github.com/rsms/inter) typeface (SIL OFL 1.1) and five icon
sets: [Lucide](https://lucide.dev) (ISC), [Iconoir](https://iconoir.com) (MIT),
[Remix Icon](https://remixicon.com) (Apache 2.0), [Solar](https://www.figma.com/community/file/1166831539721848736)
Linear (CC BY 4.0, by 480 Design) and [Material Symbols](https://fonts.google.com/icons) Rounded
(Apache 2.0). [THIRD-PARTY.md](apps/desktop/THIRD-PARTY.md) lists every bundled dependency.
