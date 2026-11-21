# ytm-maple plan

Standalone GPL-3.0-or-later desktop client named **Maple**: YouTube Music + local files, forked from
sonorahq/sonora at `e8119acf2033d83310f7a37f96273ad0dd4e7029`.

## Phase 1: workspace + fork

| Item | Status | Ref |
|---|---|---|
| Bun workspace (`apps/*`, `packages/*`), root scripts dev/build/check | done | `package.json` |
| GPL-3.0 license at root | done | `LICENSE`, `package.json` |
| Sonora tree copied into `apps/desktop` (no upstream .git) | done | `apps/desktop/` |
| Drop provider modules: spotify, apple, tidal, deezer, jellyfin, subsonic, soloist | done | `apps/desktop/crates/music/src/lib.rs` |
| Remove the dropped providers from main.rs; strip Soloist from state/views | done | |
| Remove Widevine/DRM (was Apple-only), dead code, unused deps (librespot, protobuf, opensubsonic, …), ~123 i18n keys × 17 locales | done | |
| Connect/jam: Spotify Connect (`music::connect`, `state::Devices`) removed; Sonora Sessions UI kept, trimmed to its own parts | done | |
| check + clippy + test clean (483 passed, 0 failed, 8 ignored) | done | |
| Leftovers, to clean up in the wizard phase: Subsonic/Jellyfin credential and cookie paths in `login.rs`, `shared/popups/credentials.rs`, the `settings/accounts.rs` Subsonic picker, provider brand/logo tables in `views/shared/mod.rs`, `SignInProblem::{Premium,Subscription,Region,Password}`, Spotify wording in `state/{playback,lib,session,toast}.rs`, dropped-provider icons in `assets/icons` | open | |
| First commit | open (waiting on the user) | |

## Phase 1b: sibling repos (vendored without .git, at pinned commits)

| Item | Status | Ref |
|---|---|---|
| sonora-sessions → `apps/maple.sessions` (crate `maple-sessions`, AGPL-3.0, own Cargo workspace, `@ytm-maple/sessions`), renamed, `cargo check` ok | done | upstream `a68402d` |
| sonorahq/gpui → `packages/gpui` (Apache-2.0) | done (copied) | `17c64ae` (= current pin) |
| sonorahq/ytmusic-rs → `packages/ytmusic-rs` (GPL-3.0) | done (copied) | `40bb80e` (= current pin) |
| Point `apps/desktop/Cargo.toml` gpui/gpui_platform/ytmusic at the `packages/` paths (instead of git) | done, clippy + tests pass | `apps/desktop/Cargo.toml` |
| Listening sessions feature is kept in the desktop app | done | `views/src/chrome/{session,sessions_button,members,jam}.rs` |
| Official sessions URL `wss://sessions.sonorahq.org/ws` → Maple host | open (needs a domain) | `state/src/listening/server.rs` |

## Phase 2: rename Sonora → Maple (in progress, agent)

App id: **`net.venipa.maple`** (lowercase; net.venipa is the owner's personal namespace, separate from sonorahq). Display name: **Maple**. The brand artwork is kept until the Maple logo arrives. sonorahq.org URLs are left as they are.

| Item | Status |
|---|---|
| Crate `sonora` → `maple` (binary), `package.json` scripts, `use sonora`/`Sonora` type names (e.g. `state::Sonora` global) | open |
| User-visible strings in all `.ftl` files ("Sonora" → "Maple") | open |
| App id, data/cache folder names (`dirs::…/sonora` → `maple`), window title, tray, Windows resources | open |
| Docs (CLAUDE.md/AGENTS.md) and packaging (aur/flatpak/nix): rename or drop | open |

Not migrated: data stored under the old `sonora` folders. This is a new app, so it starts fresh.

Rename status: **done** (agent). Crate/binary `maple`; `state::Maple`; all locales; data/cache dirs `maple`; app id `net.venipa.maple` (Info.plist, flatpak manifest/metainfo/scripts, Linux `app_id()`); the `maple://` scheme. check/clippy/test green (483/0/8), launches with the title "Maple".
Left pointing at upstream (owner to decide): sonorahq.org URLs, `wss://sessions.sonorahq.org/ws`, the usage-count endpoint `sonora-stats.nolight.dev` (`state/src/usage.rs`, behind the login-screen consent checkbox), the cachix cache, the Homebrew tap, README download links (`Sonora-Setup*.exe`), and the CI secrets `MAPLE_BUDDY_*` (need re-creating).

## Install report → Rybbit, sessions host (done)

- `state/src/usage.rs`: the one-time install report (behind the consent checkbox) now posts to `{MAPLE_RYBBIT_HOST}/api/track` as `custom_event` "install", with `pathname` "/install" and `properties` = JSON string {version, os}. Defaults: host `https://rybbit.venipa.net`, site `a01d1b67daf0`; optional `MAPLE_RYBBIT_KEY` (ingest-only key, sent as Bearer). All three are build-time `option_env!`; documented in the root `.env.example`. A unit test checks the payload's keys (Rybbit rejects unknown keys).
- Sessions official server: `wss://sessions.youtube-music.app/ws` (`state/src/listening/server.rs`), live once hosted.
- Removed the README "Installs" badge that read Sonora's counter.
- Bot blocking is off for the site in Rybbit, so no key is needed. Not verified against the live instance yet (no test event sent).

## Default typeface + size (done)

- Default ("auto") typeface = **Bear Sans UI** when installed, else the bundled Inter. Bear Sans UI is © Wild Edge LLC, all rights reserved, so it is not bundled. `views/src/root.rs` (`PREFERRED_FONT`, `preferred_installed`).
- Default font size **12 px**: `state/src/settings.rs` `DEFAULT_FONT_SIZE`, `ui/src/theme.rs` dark/light `font_size`.
- Verified: clippy clean, tests 483/0/8, a launch screenshot shows Bear Sans at 12 px.

## Phase 3: onboarding wizard (picked 1C 2C 3B 4 = rename)

Mockup: `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\32789-1795250559\content\ytm-onboarding.html`

Replaces the single sign-in card in `views/src/screens/login.rs`. The frosted card stays on the Lattice backdrop, with step dots and a "Step N of 3" label at the top.

1. **Sign in.** Main button "Sign in with YouTube Music" (Google sign-in in the webview, `SignIn::Secret`), a quiet "Paste cookies manually" link (opens the existing secret prompt), then "or" and "Use Guest mode" (`SignIn::Anonymous`). No choice dialog. The account chooser (brand accounts) still appears as a modal when needed.
2. **Music on this computer.** A folder list with remove (✕) and "+ Add folder" (system picker, same store as Settings › Library). Skip and Continue buttons.
3. **You're signed in.** The account (avatar, name) with a Premium or Free badge and a list of what Premium unlocks, then Continue and "Use another account". In guest mode this step says "Guest mode" with no badge.

- The logo is a placeholder until the owner supplies the Maple character art (`brand/…svg`).
- Premium detection: nothing exists yet. Plan: treat the account as Premium when YouTube offers the 256 kbps AAC/Opus formats on a probed stream (`youtube/playback.rs` QUALITIES "High"). If detection fails, hide the badge. To be confirmed against what the web client sends.
- Copy: `login-welcome-detail` is replaced, the Spotify and Apple errors are removed, and new keys are added for steps 2 and 3.

| Item | Status |
|---|---|
| Step state (index, skip/continue) in the login view | open |
| Step 1 buttons | open |
| Step 2 folders | open |
| Step 3 account + Premium badge | open |
| Premium detection in `music::youtube` | open (research) |

## Phase 4: YouTube Music-style player bar + expanded player (Quiet = today's Sonora style)

Mockup: `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\32789-1795250559\content\player-bar-expand.html`.
**Picks: 1A 2A 3A 4B.** 2A tab style, round 2 (`…\content\player-tabs.html`): **5B**, pill chips with icon + label, sized to their text, on the left. The selected chip is filled in the foreground colour (`theme.primary` / `primary_foreground`); the others use a translucent fill. This may need a small chip element in `ui` (check `ui/src/filters.rs` first).
- 1A: YouTube Music web bar. Transport + time left, song + 👎/👍/⋯ centre, volume/repeat/shuffle/▲ right, thin seek line on the top edge (larger hover hit area). Clicking empty bar space opens the player; ⛶ is removed.
- 2A: expanded player in the content area (sidebar + bar stay, ▲→▼). Artwork left; Up next / Lyrics / Related tabs right; stacks when narrow; ambient tint from the artwork. Esc, ▼ or a bar click closes it.
- 3A: Up next = "Playing from X" + your queue, then a divider with an Autoplay switch, then dimmed station suggestions, which need to be fetched ahead of time.
- 4B: "Player style" (YouTube Music | Quiet) in Settings › Player, plus a checkable "Quiet player" item in the bar's menu and ⋯ button. Quiet = today's Sonora bar layouts + ⛶ full-window view. Touches `views/src/chrome/player_bar.rs`, `views/src/shells/fullscreen.rs`, `views/src/chrome/aside.rs` (queue), `logic/src/station.rs`, and the setting in `state/src/settings.rs`.

| Item | Status |
|---|---|
| Picks (bar layout, expanded page, autoplay in Up next, Quiet toggle placement) | open |

## Phase 5: title-bar search, sidebar, Settings for YouTube Music + local

Mockup: `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\32789-1795250559\content\shell-search-settings.html`. **Picks: 1A 2A 3B 4A 5A.**
- 1A: an always-visible 480 px search field in the title-bar centre (shrinks to an icon when narrow), **respecting the rounding setting** (corners follow `Corners`/`ui::corners(theme.radius)`, not a fixed radius). The dropdown shows YouTube suggestions and top results incl. local; Enter opens the Search page; Ctrl+K and `/` focus it; the Search sidebar row is removed; the page filter (funnel) stays on the right.
- 2A: sidebar Home · Explore · Library · On this computer · History, then playlists/pins. Library page: pill tabs Playlists/Songs/Albums/Artists/Subscriptions/Uploads, plus a source filter All / YouTube Music / On this computer. Need to check that the YouTube client can fetch Explore, Subscriptions and Uploads.
- 3B: Settings takes over the sidebar. A settings rail with "‹ Back to music", the 5A groups as rail items, and About Maple at the bottom. While Settings is open, the title-bar field becomes "Search settings".
- 4A: pill chips are the **default tab style app-wide** (player tabs, Library tabs, anywhere `TabBar` is used).
- 5A: rail groups Account (YouTube Music, On this computer, General, About) · Playback (quality + Premium hint, gapless, autoplay, SponsorBlock, Sound, Storage) · Lyrics (+ sources without the dropped services) · Appearance (theme, Player style YouTube Music/Quiet + Quiet bar layouts, Now playing) · Integrations (Discord, Scrobbling, Sessions → Maple Sessions) · Shortcuts.
Touches `views/src/chrome/title_bar.rs`, `chrome/sidebar_left.rs`, `shared/powerbar.rs`, `screens/settings/*`, `router/src/lib.rs` (`SettingsPage`/`SettingsTab`/nav).

| Item | Status |
|---|---|
| Picks (search, sidebar, settings layout, tab style, regrouping) | open |

## Later: open questions

- YouTube Music parity: Premium features (256k streams, downloads/offline, no ads), auth method, PO token flow.
- Maple logo art (the owner supplies it).
