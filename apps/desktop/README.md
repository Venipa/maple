<div align="center">

<img src="./.github/readme-icon.svg" alt="" width="60" height="60">

<h1>Maple</h1>

[![Build](https://img.shields.io/github/actions/workflow/status/Venipa/maple/release.yml?style=flat-square&label=build)](https://github.com/Venipa/maple/actions/workflows/release.yml)
[![License](https://img.shields.io/github/license/Venipa/maple?style=flat-square&label=license&cacheSeconds=3600)](./COPYING)

### A native, familiar music streaming client

Stream from your favorite services and play local files — all in one **native** app.
</div>

<div align="center">
    <table>
      <tr>
        <td colspan="2">
          <img width="1556" height="967" alt="image" src="https://github.com/user-attachments/assets/c797cb19-9631-45b0-91b6-695f28f4143d" />
        </td>
      </tr>
      <tr>
        <td width="50%">
          <img width="1555" height="966" alt="image" src="https://github.com/user-attachments/assets/b556bcd0-2823-485f-83f3-41e1099fdc45" />
        </td>
        <td width="50%">
          <img width="1555" height="966" alt="image" src="https://github.com/user-attachments/assets/f27400ab-9264-4d82-9a70-e0a60e0c3a5f" />
        </td>
      </tr>
    </table>
</div>
<div align="center">
    <sub>
      Adaptive themes are optional. Everything is (or will be) customizable.
    </sub>
</div>

> [!IMPORTANT]
> **Maple is not a piracy tool.**
>
> Maple is not a platform for obtaining or sharing copyrighted material. We will not implement any functions that can be used to export decrypted streams, DRM licenses, content keys, or to convert protected streams into media files.
>
> Maple is not designed to circumvent subscriptions or other restrictions put in place by music streaming platforms. If the service demands that you have a valid subscription in order to play back their tracks, so will Maple.
>
> Features aimed at ripping, downloading, distributing, or gaining access to protected streaming content are out of scope for the project.

## Installation

Every release on [Releases](https://github.com/Venipa/maple/releases/latest) has:

- macOS (Apple silicon): `maple-<version>-macos-arm64.dmg`
- Windows x64: the `Maple-Setup` installer, or the portable `maple-<version>-windows-x64.exe`

On macOS, clear the quarantine flag after installing:

```sh
xattr -dr com.apple.quarantine /Applications/Maple.app
```

### Nix

Install `inputs.maple.packages.${system}.default` from the flake:

```nix
inputs.maple.url = "github:Venipa/maple?dir=apps/desktop";
```

Building from source on macOS needs Xcode added to the Nix store, because the shaders compile with Apple's Metal compiler.

Configuration with NixOS or Home Manager is provided by the module under `programs.maple`.

```nix
{ inputs, ... }: {
  imports = [ inputs.maple.nixosModules.default ]; # NixOS
  # imports = [ inputs.maple.homeModules.default ]; # Home Manager
  programs.maple = {
    enable = true;
    settings = {
      provider = "youtube";
      gapless = true;
      appearance.theme = "dark";
    };
  };
}
```

## Translations

<!-- i18n:start -->

| Language | Translated | Coverage |
| --- | --- | --- |
| English (`en-US`) | 1342/1342 | 100% |
| Deutsch (`de`) | 1030/1342 | 77% |
| Español (`es`) | 1028/1342 | 77% |
| Français (`fr`) | 1029/1342 | 77% |
| Italiano (`it`) | 1028/1342 | 77% |
| Bahasa Indonesia (`id`) | 1332/1342 | 99% |
| 日本語 (`ja`) | 1028/1342 | 77% |
| 한국어 (`ko`) | 1333/1342 | 99% |
| Русский (`ru`) | 1129/1342 | 84% |
| Українська (`uk`) | 1030/1342 | 77% |
| Polski (`pl`) | 1030/1342 | 77% |
| Čeština (`cs`) | 1028/1342 | 77% |
| Português (Brasil) (`pt-BR`) | 1028/1342 | 77% |
| Português (Portugal) (`pt-PT`) | 1028/1342 | 77% |
| 简体中文 (`zh-CN`) | 1028/1342 | 77% |
| Türkçe (`tr`) | 1338/1342 | 100% |
| Shqip (`sq`) | 1028/1342 | 77% |
| Tiếng Việt (`vi`) | 1250/1342 | 93% |

<!-- i18n:end -->

## Star History

<a href="https://www.star-history.com/?repos=Venipa%2Fmaple&type=date&logscale=&legend=top-left">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=Venipa/maple&type=date&theme=dark&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=Venipa/maple&type=date&legend=top-left" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=Venipa/maple&type=date&legend=top-left" />
 </picture>
</a>

## Credits

Maple is built with the help of some incredible open-source projects, including:

- [Zed](https://github.com/zed-industries/zed) — a wonderful editor (~~ab~~)used by all core team members. Conveniently provides `gpui` — their native Rust rendering stack.
- [librespot](https://github.com/librespot-org/librespot) — Spotify playback and library integration.
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) — certain YouTube ideas implemented in [ytmusic-rs](../../packages/ytmusic-rs) :)

## License

Copyright (C) 2026 Maple Contributors.

Maple is free software, released under the [GNU General Public License version
3 or later](COPYING).

Maple is an unofficial client and is not affiliated with, endorsed by, or
sponsored by Spotify AB.

The binary also embeds the [Inter](https://github.com/rsms/inter) typeface (SIL
Open Font License 1.1) and five interchangeable icon sets:
[Lucide](https://lucide.dev) (ISC), [Iconoir](https://iconoir.com) (MIT),
[Remix Icon](https://remixicon.com) 4.8.0 (Apache 2.0) and the
[Solar](https://www.figma.com/community/file/1166831539721848736) Linear set
(CC BY 4.0, by 480 Design) and
[Material Symbols](https://fonts.google.com/icons) Rounded (Apache 2.0). Each pack keeps its licence beside its files in
`assets/icons`. `THIRD-PARTY.md` lists every bundled dependency.
