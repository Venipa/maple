# ytm-maple plan

Standalone GPL-3.0-or-later desktop client named **Maple**: YouTube Music + local files.

## Phase 1: workspace + fork

| Item | Status | Ref |
|---|---|---|
| Bun workspace (`apps/*`, `packages/*`), root scripts dev/build/check | done | `package.json` |
| GPL-3.0 license at root | done | `LICENSE`, `package.json` |
| Desktop app tree in `apps/desktop` | done | `apps/desktop/` |
| Drop provider modules: spotify, apple, tidal, deezer, jellyfin, subsonic, soloist | done | `apps/desktop/crates/music/src/lib.rs` |
| Remove the dropped providers from main.rs; strip Soloist from state/views | done | |
| Remove Widevine/DRM (was Apple-only), dead code, unused deps (librespot, protobuf, opensubsonic, …), ~123 i18n keys × 17 locales | done | |
| Connect/jam: Spotify Connect (`music::connect`, `state::Devices`) removed; Sessions UI kept, trimmed to its own parts | done | |
| check + clippy + test clean (483 passed, 0 failed, 8 ignored) | done | |
| Leftovers, to clean up in the wizard phase: Subsonic/Jellyfin credential and cookie paths in `login.rs`, `shared/popups/credentials.rs`, the `settings/accounts.rs` Subsonic picker, provider brand/logo tables in `views/shared/mod.rs`, `SignInProblem::{Premium,Subscription,Region,Password}`, Spotify wording in `state/{playback,lib,session,toast}.rs`, dropped-provider icons in `assets/icons` | open | |
| First commit + push | done | `b6b9f70` on origin/master (SSH remote) |

## Phase 1b: sibling packages

| Item | Status | Ref |
|---|---|---|
| `apps/maple.sessions` (crate `maple-sessions`, AGPL-3.0, own Cargo workspace, `@ytm-maple/sessions`), `cargo check` ok | done | |
| `packages/gpui` (Apache-2.0) | done | |
| `packages/ytmusic-rs` (GPL-3.0) | done | |
| Point `apps/desktop/Cargo.toml` gpui/gpui_platform/ytmusic at the `packages/` paths (instead of git) | done, clippy + tests pass | `apps/desktop/Cargo.toml` |
| Listening sessions feature is kept in the desktop app | done | `views/src/chrome/{session,sessions_button,members,jam}.rs` |
| Official sessions URL → Maple host | done | `state/src/listening/server.rs` |

## Phase 2: Maple identity (done)

App id **`net.venipa.maple`**, display name **Maple**, crate/binary `maple`, `state::Maple`, data/cache dirs `maple`, the `maple://` scheme, all locales. No legacy migrations anywhere (Maple is unreleased). CI secrets `MAPLE_BUDDY_*` need creating if those workflows are used.

## Install report → Rybbit, sessions host (done)

- `state/src/usage.rs`: the one-time install report (behind the consent checkbox) now posts to `{MAPLE_RYBBIT_HOST}/api/track` as `custom_event` "install", with `pathname` "/install" and `properties` = JSON string {version, os}. Defaults: host `https://rybbit.venipa.net`, site `a01d1b67daf0`; optional `MAPLE_RYBBIT_KEY` (ingest-only key, sent as Bearer). All three are build-time `option_env!`; documented in the root `.env.example`. A unit test checks the payload's keys (Rybbit rejects unknown keys).
- Sessions official server: `wss://sessions.youtube-music.app/ws` (`state/src/listening/server.rs`), live once hosted.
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
| Step state (index, skip/continue) in the login view | done (`views/src/screens/login.rs`, `root.rs`) |
| Step 1 buttons | done, screenshot matches 1C |
| Step 2 folders | done (not screenshotted) |
| Step 3 account + Premium badge | done (guest path seen; signed-in path untested) |
| Premium detection in `music::youtube` | done, **unverified**: itag 141/774 offered for probe `dQw4w9WgXcQ` (`ytmusic-rs/src/player.rs` `offers_premium`), None when unknown |

## Phase 4: YouTube Music-style player bar + expanded player (Quiet = the classic style)

Mockup: `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\32789-1795250559\content\player-bar-expand.html`.
**Picks: 1A 2A 3A 4B.** 2A tab style, round 2 (`…\content\player-tabs.html`): **5B**, pill chips with icon + label, sized to their text, on the left. The selected chip is filled in the foreground colour (`theme.primary` / `primary_foreground`); the others use a translucent fill. This may need a small chip element in `ui` (check `ui/src/filters.rs` first).
- 1A: YouTube Music web bar. Transport + time left, song + 👎/👍/⋯ centre, volume/repeat/shuffle/▲ right, thin seek line on the top edge (larger hover hit area). Clicking empty bar space opens the player; ⛶ is removed.
- 2A: expanded player in the content area (sidebar + bar stay, ▲→▼). Artwork left; Up next / Lyrics / Related tabs right; stacks when narrow; ambient tint from the artwork. Esc, ▼ or a bar click closes it.
- 3A: Up next = "Playing from X" + your queue, then a divider with an Autoplay switch, then dimmed station suggestions, which need to be fetched ahead of time.
- 4B: "Player style" (YouTube Music | Quiet) in Settings › Player, plus a checkable "Quiet player" item in the bar's menu and ⋯ button. Quiet = the classic bar layouts + ⛶ full-window view. Touches `views/src/chrome/player_bar.rs`, `views/src/shells/fullscreen.rs`, `views/src/chrome/aside.rs` (queue), `logic/src/station.rs`, and the setting in `state/src/settings.rs`.

| Item | Status |
|---|---|
| Picks (bar layout, expanded page, autoplay in Up next, Quiet toggle placement) | done (1A 2A 3A 4B 5B) |
| Build: Player style setting, YTM bar (`chrome/player_bar/ytm.rs`), expanded player (`chrome/expanded.rs`), Autoplay divider (`chrome/aside.rs`), `ui::Button::chip`, dislike (`MusicApi::set_track_disliked`) | built, uncommitted; verified in Guest mode (`F:	mpytm-maple-rsshotsplayer-*.png`) |
| Open: Related tab is an empty state (no per-track related API); dislike not exercised signed in; year not shown (Track has none) | open |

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
| Picks (search, sidebar, settings layout, tab style, regrouping) | done: 1A 2A 3B 4A 5A (mockup `shell-search-settings.html`) |
| Shell part 1: title-bar search (1A), sidebar (2A), Explore, Library pill tabs + source chips, Uploads, pill tabs app-wide (4A) | built, uncommitted (`powerbar.rs` is now the title-bar field + dropdown; `youtube/explore.rs`, `state/explore.rs`, `screens/explore.rs`, `screens/library/mod.rs`, `ui/tabs.rs`); screenshots in `shots/` |
| Settings rail (3B) and groups (5A) | built, uncommitted: `router/src/lib.rs` (`SettingsTab` = Account/Playback/Lyrics/Appearance/Integrations/Shortcuts/About, `SettingsPage::{Account, Sessions}`, no Providers/MusicFolders), `router/src/navigation.rs` (`leave_settings`), `chrome/sidebar_left.rs` (`settings_rail`), `screens/settings/{accounts,playback,header,sessions,lyrics}.rs`; shots `shots/settings-{account,playback,appearance,search}.png` |
| Title-bar search centred on the window + cleared on navigation | built, uncommitted: `chrome/title_bar.rs` (`centring`, measured; 0.5 px off at 1481 px), `shared/powerbar.rs` (settings field, clears on move); `shots/search-centred.png` |

## App icon (Maple leaf)

Mockups in `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\32789-1795250559\content\`: `maple-icon.html` (round 1, geometric) was rejected by the owner: "more anime related, still minimal, not hard shapes". Round 2: `maple-icon-v2.html` (A leaf spirit, B headphone girl, C sleepy leaf note, D cat-ear headphones): owner picked **D**, light mode, with the ears seated on the band. Round 3: `maple-icon-v3.html` (ear fix check + light colours A cream/plum, B cream/coral, C white/lavender): owner picked **2B**, asked for rounded ears that don't poke inside the band. Round 4: `maple-icon-v4.html` (soft ears clipped to the band's outer edge): **approved** ("use it for now").
- Exported with icon-creator (master + small variant for 16-32 px) to `F:\tmp\ytm-maple-rs\icons\maple\`; copied into `assets/windows/maple.ico`, `assets/macos/maple.icns`, `assets/{macos,windows,linux}/maple.svg`, `assets/linux/icons/hicolor/*/apps/maple.png`, `assets/tray/template-{18,36}.png` (single-colour silhouette). Seen in the wizard (`F:\tmp\ytm-maple-rs\shots\wizard-check.png`).
- Done: `assets/macos/maple.icon` (flower + headphones layers on a #fff8f2 fill, cut from `assets/macos/maple.svg`) and `Assets.car` compiled with actool on the Mac. `scripts/generate-icons.py` still draws from the old bar master `assets/icon.svg` and would overwrite every icon, so don't run it until the master is replaced. Open: `assets/icons/common/maple.svg` (single-colour UI glyph, used in the Discord preview; still the old bars).

## Onboarding style (colours, background, layout)

Mockup: `onboarding-style.html` (same brainstorm folder; generated by `F:\tmp\ytm-maple-rs\gen_onboarding_style.py`). Round 1 picks: **1D 2B 3C** (cream light background, card + art panel, maple red on cream), and the owner asked for more options. Round 2: `onboarding-style-v3.html` (v2 had a wrong subtitle): variants of the background, art panel and red accent, plus a new card-style row. Round 2 picks: **1B 2D 3B 4A**, with 2D changed to hold only the bare inner mark (headphones + leaf, no tile) as a vector (`F:\tmp\ytm-maple-rs\icons\maple\mark.svg`). Check page with steps 1-3: `onboarding-style-check.html`. Owner: "inner is not centered otherwise it looks good", so the mark's viewBox was re-centred on its ink box (`4 1.3 92 92`; margins 43/163 px at 1000 px, equal on each axis) in `onboarding-style-check-v2.html`. **Approved, building (agent).** Owner then saw the mark shifted left: a mockup bug (the mark's viewBox nested inside another, ~4 units left); fixed in `onboarding-style-check-v3.html` (measured: mark centre 148.5 vs disc centre ~150 in a 250 px badge). The mark file was already centred.
- Build notes: the cream background with leaves drifting (static when reduced motion is on), the card on the left, a round badge with the bare mark on the right (falls back to the card only when narrow), coral-to-red gradient primary button and dots, frosted white card. Keep the leaves clear of the text. The onboarding is light even when the app is dark.

## Onboarding: antialiasing + dark mode

- Owner saw aliased SVG edges in the built onboarding. Cause: gpui rasterises an `img()` SVG at its intrinsic size x2 (mark.svg said 512, so a 1024 px raster), and the D3D sampler shrinks it about 7x without mipmaps. Fixed: intrinsic size = display size (160); a pixel zoom shows blended edges.
- Dark-mode onboarding (the app follows the system theme at first): mockup `onboarding-dark-v2.html` (v1 lost the active step dot). Row 1 palette: A ember plum / B app charcoal / C autumn night. Row 2 badge: A dark disc / B cream moon. **Picked 1A 2A** (ember plum, dark disc). **Built**: palette `ui::Brand` (`crates/ui/src/brand.rs`, light/dark chosen from the theme's background lightness), gradient buttons via a wrapper div (primary buttons lose their hover state), radial glows approximated with concentric discs (gpui has no radial gradient), mark asset `assets/brand/maple-mark.svg` at 160 px intrinsic size (antialiased; centred within 1 px), leaves `icons/maple-leaf.svg` drifting at 30 Hz, static with reduced motion. Dark verified on screen (`shots/onboarding-dark-step1.png`); light not re-captured after the palette refactor (system is dark). The build agent is told to keep the onboarding palette swappable (light set now, dark set chosen by appearance).

## Hot reload + search field size

- `dx` (dioxus-cli 0.7.10, matching gpui's pinned `subsecond`) for `bun run dev:hot`.
- Owner: "search bar is too big, work on it once we have dx hot reload ready". Size the title-bar field live with hot reload (its size is kept in one module const).

## Expanded player layout (round 2)

Owner: too much empty space on the right; the left cover is blurry (a bug: the small thumbnail is upscaled, so the fix is to request large artwork, sent to the bar-fix agent). Mockup `expanded-layout-v2.html`: A balanced centred pair / B wide queue with album + duration columns / C immersive blurred-art backdrop / D art grows, queue fixed width. **Picked A** (balanced centred pair: cover up to 560 px, queue up to 620 px, about 56 px gap, equal side margins): sent to the bar-fix agent.
- Owner: "allow different player styles, current is youtube music defaults". Answered: the expanded layouts become selectable Player styles: YouTube Music (A, default), Wide queue (B), Immersive (C), Big cover (D), and Quiet (unchanged). Non-Quiet styles share the YouTube Music bar. Sent to the bar-fix agent.

## Account page (multiple YouTube Music accounts) + add-folder wizard

Owner: buttons are missing icons (Switch account, Paste cookies manually, others); several YouTube Music accounts with the active one on top; Add folder opens a dialog wizard (pick a directory, then pick subfolders or the whole root). Mockup `account-folders-v3.html`: 1 layout A active card + others list / B one list / C avatar switcher; 2 adding A menu / B inline; 3 icons (just check); 4 wizard A whole-or-tree / B flat first-level list / C column browser. **Picked 1A 2A 3A 4A**. Brief: `F:\tmp\ytm-maple-rs\handoff\account-brief.md`; starts after the bar-fix agent commits (they share settings and session files).

## Expanded player: background reach + opening it from the Quiet bars

Owner: the expanded player should be available from the other bar styles too, and its background should be able to fill other parts of the UI (sidebar, control bar on top, player bar). Mockup `expanded-reach.html`: 1 reach A content only / B whole window (frosted chrome) / C all but the sidebar; 2 Quiet bars A click the bar + keep ⛶ / B ▲ replaces ⛶ / C ▲ next to ⛶. **Picked 1B 2A**: the expanded background fills the whole window (title bar, sidebar and player bar go frosted/translucent over the cover tint, for every expanded style); in the Quiet layouts, clicking an empty part of the bar opens the expanded player and ⛶ still opens the full-window view. Build after the account team (same player and chrome files).

Status: **done** (1B whole-window tint via `ExpandedWash` in `root.rs`, chrome frosts through `ui::backdrop_glass`; 2A Quiet bars open the YouTube Music layout on a bare-bar click, guards in `player_bar.rs`). Pending the owner's visual check.

## Later: open questions

- YouTube Music parity: Premium features (256k streams, downloads/offline, no ads), auth method, PO token flow.
- Maple logo art (the owner supplies it).

## Expanded view vs right sidebar

Owner: the expanded view and the right sidebar give two right-hand panels. Mockup `expanded-sidebar.html` (generator `F:\tmp\ytm-maple-rs\gen_expanded_sidebar.py`): row 1 A expanded hides the sidebar / B the sidebar becomes the queue column (cover-only expanded) / C the sidebar turns into Related / D one column, the title-bar toggle folds the tabs column; row 2 toggle while expanded: A hidden / B disabled / C folds the column + player-bar buttons pick the tab. **Picked 1D 2C** (owner: "ur pick"). Added to the UI batch agent as item 6.

## Dialogs, settings layout, profile menu

Mockup `dialogs-settings-menu.html` (generator `F:\tmp\ytm-maple-rs\gen_dsm.py`): row 1 dialogs A frosted / B solid + scrim / C solid + blurred scrim / D follows Blur UI; row 2 settings A long page / B grouped cards / C two-pane / D live preview + jump chips; row 3 profile menu A today / B header + switch submenu + sign out / C B + quick toggles / D header + tiles + inline accounts + sign out. **Picked 1D 2B**, profile menu **3 = C+D combined, options requested** (round 2: `profile-menu-v2.html`). Build 1D (dialogs follow Blur UI, adaptive tint) and 2B (settings sections as cards) after UI batch 2 lands.
- Profile menu round 2 (`profile-menu-v2.html`): owner picked **1B with the account list moved into a "Switch account ›" submenu** and **2A Dark/Light as a select** (not toggle/radio). Check page `profile-menu-v3.html` coming; build with 1D + 2B after UI batch 2.
- Profile menu final: `profile-menu-v4.html` approved ("1 ok"): Theme ›  submenu with all themes + swatches + Browse community themes; Switch account › submenu. Building with 1D + 2B (UI batch 3 agent).

## Related tab layout

Owner: propose a Related layout (contents look shifted). Mockup `related-layout.html` (generator `F:\tmp\ytm-maple-rs\gen_related.py`): row 1 A song list + small rails / B vertical lists only / C 3-column grid / D Related takes full width (cover shrinks to a header strip); row 2 A same 620 px column / B up to 760 px. **Picked 1A 2A**: songs as Up next-style rows, other shelves as small rails, same 620 px column aligned to the tabs. Building (agent).

## About page

Mockup `about-page.html`: **picked 1A** (hero badge + Updates/Links/Contributors cards) **2B** (contributors from git history at build time); row 3 dropped. Building (agent).

## YouTube Music 2025 bar

From the owner screenshot `J:\Downloads\yt12.png`. Mockup `ytm-bar-2025.html` (generator `F:\tmp\ytm-maple-rs\gen_ytm_bar_2025.py`): row 1 bar A faithful / B keep ▲ + repeat/shuffle right / C no counts / D faithful, count if available, song block expands; row 2 expanded A underlined tabs + Playing from/Save / B pills + Playing from/Save / C underlined tabs, Save on the tab row; row 3 A replace the old bar / B keep both. **Picked 1D 2B 3A** with tweaks: keep ▲, remove the ⋯ button (right-click menu stays), pill tabs + "Playing from" with a small Save button, replaces the old YouTube Music bar. Building (agent).

## M3 overhaul (exploration)

Owner: propose a UI/UX overhaul that mixes Material 3 with the current design, keeping tonal/adaptive colours and blur, before any big work. Design agent (Opus) is drawing `m3-overhaul*.html`: direction, colour system, blur/elevation, shape/density, navigation, player/expanded, component sheet, typography. Waiting.

## Video playback (research)

Owner: allow video playback; audio stays first; video only with an account. Research agent (Opus) writing `F:\tmp\ytm-maple-rs\handoff\video-research.md`, plus `video-playback.html` if a viable path exists. **Viable**: DASH video-only H.264 720p, ffmpeg (LGPL DLLs), GPUI-drawn frames, synced to the audio engine clock; about 3–4k lines, 3–5 weeks. Preview `video-playback.html` (agent picks 1A 2A 3B 4B). Waiting on the owner.
- M3 owner picks (raw): "1b+d mix (show options), 2ac (allow picking 2ad as option), 2bb, 3b". Sent to the design agent: finish rows 4–8, then `m3-overhaul-direction-v2.html` with 1B+1D mix variants.
- Video picks **1A 2A 3B 4B**. Phase 1 (formats + counterpart parsing, provider API, engine clock, state Video entity + settings, Song↔Video audio swap; no decoder/UI) building (Opus agent). Phase 2 plan -> `F:\tmp\ytm-maple-rs\handoff\video-phase2.md`.
- M3 letter legend (page 1): row 1 A light-touch / B Expressive / C Material glass / D tonal sheet; 2a seed A artwork / B accent / C artwork when Adaptive else accent / D system accent; 2b A tonal spot / B content / C vibrant / D expressive; 3 A only floating frost / B floating frost + chrome on the cover wash / C glass everywhere. Recorded: 1 = B+D mix (round `m3-overhaul-direction-v2.html`), 2a C (D selectable), 2b B (content), 3 B. Open: v2 page (1A–1D + accent check), page 2 rows 4a–6b, page 3 rows 7–8. Generators in `F:\tmp\ytm-maple-rs\gen_m3\`; colours from material-color-utilities 0.4.0.
- M3 page 2 **picked**: 4a A (keep Corners setting mapped to M3 scale, concentric), 4b B (density −2 = today), 5a C (drawer ↔ rail), 5b A (full-round M3 search + docked results), 6a C (approved bar with M3 parts), 6b B (pills, selected in primary). Open: v2 (1A–1D + accent), page 3 (7, 8).
- M3 **all picks done**: direction **1A** (calm tonal sheet + expressive type/tonal chips/connected like group/thick sliders, approved bar), accent check OK (Adaptive + Accent: Maple | System accent | Custom), page 3: 7 OK, **8B**. Build in phases (plan `docs/m3-plan.md`): M3-1 foundation in `ui` (HCT tonal palettes + content scheme, M3 colour roles in Theme, shape scale mapped to Corners, state layers), M3-2 accent/adaptive settings wiring in `state` (after video phase 1), M3-3 chrome (sheet, wash, rail, search bar), M3-4 components (chips, sliders, connected group, dialogs, menus), M3-5 screens (Home shelves, settings, onboarding).
- M3 build paused until the video lane is done (owner).
- Video phase 1 **done** (`4b7ac54`): video formats + counterpart parsing (ytmusic-rs), `MusicApi::video_stream`/`counterpart`, engine `Clock`, `state::Video` + `VideoSettings` (videos off by default). Phase 2 plan `F:\tmp\ytm-maple-rs\handoff\video-phase2.md`. Owner to confirm: signed-in formats (`RUST_LOG=ytmusic=debug`), ffmpeg LGPL vs OS decoders + where to install, whether Video mode sticks across tracks.
- Video decoders (owner): per-platform OS decoders (Windows Media Foundation, macOS VideoToolbox); **no Linux video for now**; ffmpeg later as an optional fallback in a separate setup file. Lead defaults: Video mode sticks across tracks; M3 resumes after video phase 2. Phase 2 building (Opus agent).
- Video is **streamed only** (owner): browser-like range requests and headers to googlevideo, a bounded in-memory buffer, nothing written to disk; audio caching unchanged.
- Video phase 2 status (Opus agent):
  - 2.1 fetch + demux **done** (`8b0f3e3`): `ytmusic::VideoStream` (one `Range` request per DASH segment, music.youtube.com `Origin`/`Referer`, `Accept: */*`, `Accept-Encoding: identity`, `If-Range` on the first answer's ETag, url renewal with a minted token), avc1 only. `music::video::mp4` reads `moov`/`avcC`/`sidx` and `moof`/`mdat` samples. Not `music::stream`: that spools whole files to an unlinked cache file, so video keeps its own memory-only window (3 segments ahead, dropped as decoded or on seek/stop). No disk, no vault.
  - 2.2 decoder **done** (`8b0f3e3`): `VideoDecoder` trait (NV12 out, made on the lane thread); Windows Media Foundation H.264 MFT, D3D11 hardware when the MFT is D3D11-aware (software with `MAPLE_VIDEO_SOFTWARE=1` or when no device), NV12 read back via `IMF2DBuffer`, BT.709 NV12->BGRA scaled to the drawn size in one pass. Fixture test (256x144 ffmpeg testsrc) decodes 20/20 frames in both modes.
  - 2.3 sync **done**: decode thread follows `music::Clock`, keeps 10 pictures queued, drops pictures >40 ms late, holds on pause, re-seeks on a clock jump (>1 s ahead of the decoder or >1 s behind the queue) to the `sidx` segment; painter takes the newest picture <= clock - 40 ms (output latency guess).
  - 2.4 UI **done**: `views::chrome::video` (`VideoPicture` entity repaints on a 20 ms tick only while playing; reduced motion = first picture held), Song | Video `TabBar` above the cover, guests see it disabled with a lock + "Sign in to watch videos"; hidden without a linked video and on Linux. Settings > Playback "Videos" group (YouTube only): Music videos switch (disabled on Linux with the reason), Resolution Auto(720)/480/720/1080, Audio only on metered (Windows `ConnectionCost`, macOS `NWPathMonitor`, cached 30 s). Video mode sticks across tracks. One toast per session on failure, then the cover.
  - 2.5 macOS VideoToolbox backend **written, untested** (cannot compile here): `music/src/video/video_toolbox.rs`, NV12 `CVPixelBuffer`, own reorder buffer of 4.
  - Open: signed-in live check by the owner; output latency measure; gpui `PaintSurface` for DirectX/wgpu (v2, removes the per-frame atlas texture); ffmpeg fallback (VP9, Linux) behind `VideoDecoder`; OMV/UGC tracks without a song counterpart show no switch yet.
- Video UI additions (owner): enlarge when the right column is folded, plus a fullscreen video button/shortcut; opaque accent-tinted buffering/loading overlay with the 12-bar spinner, fading. Building (agent).
- Video enlarge, full-window video (`v`), buffering overlay, left column centred: done `736b44a`.
- M3-1 open points accepted (owner: "continue"): Round xl 32 px, selection = primary_container, nested "roles" in theme files. M3-2 (accent / adaptive / system accent wiring, THIRD-PARTY regeneration) building on feat/m3-overhaul.

## Account menu (owner picks 2026-11-21, mockup F:\tmp\ytm-maple-rs\.superpowers\brainstorm\32789-1795250559\content\profile-menu.html)
- 1A header + list, NO tiles (Account/History/Settings as rows); 2A flyout submenu, drill-in with Back when no room; 3B width ~21.5rem clamped 260-400px, name wraps 2 lines, identity + Sign out pinned, middle scrolls; 4B avatar max(36px, 3x font). Status: done (menu.rs drill-in + Back, account_menu.rs rows/pinned footer/scaled sizes; owner checks pending).

## Settings side nav (owner picks 2026-11-21, mockup F:\tmp\ytm-maple-rs\.superpowers\brainstorm\32789-1795250559\content\settings-sidenav.html)
- 1C groups open to their pages on a guide line; 2B active = fill + 3px marker bar + semibold; 3B sidebar toggle folds settings nav to icon rail; 4A search stays in title bar. Status: done (sidebar_left.rs settings_rail/section_rows, settings/mod.rs SectionSpy scroll-spy, workspace toggled_open). Deviations: active row keeps its padding (marker sits in it, icons stay aligned); sub-row marker straddles the guide line. Needs a dx restart.

## Home layout (owner picks 2026-11-21, mockup F:\tmp\ytm-maple-rs\.superpowers\brainstorm\32789-1795250559\content\home-layout.html)
- 1D greeting + chips + tonal tiles; 2B Quick picks frameless 4-row columns scrolling sideways, next column peeks, play on hover; 3A shelves stay carousels with arrows; 4B chip row pinned under title bar (All, Local files, moods; parse mood chips from home feed). Status: done (ytmusic parse::chips + test, music HomeChip/home_paged(chip), state HomeFilter/select/chips/recent, views home/mod.rs greeting+tiles+picks Rail+TabBar chips, ui tabs.rs chip fades). Deviations: tiles are Favorites + listen-again items, so Quick picks drop the listen-again rows; chip row hidden when only All applies (signed out, no local folder); Quick picks hidden under a mood with no picks; greeting has 3 parts (night counts as evening). Needs a dx restart (struct layouts, ytmusic path dep).

## Subscribe to artists

Mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\40567-1795712323\content\artist-subscribe.html`. **Picked 1B 2AB 3A**: the artist page's heart becomes a "Subscribe · 3.4M" / "Subscribed · 3.4M" pill and the subscriber count leaves the meta line; search artist rows and single-artist album and song pages get a small Subscribe pill; artist menus show a Subscribe tile instead of the heart. Subscribing is the existing `Library::toggle_artist` / `set_artist_saved` (YouTube Music channel subscription, listed in Favorites and Subscriptions).

| Item | Status |
|---|---|
| Save in Up next opens Add to playlist | done (`7c255af`) |
| 1B artist page pill | built, unverified in the app (`shared/subscribe.rs`) |
| 2A search artist rows | built, unverified in the app (`shared/subscribe.rs`) |
| 2B album + song pages | built, unverified in the app (`shared/subscribe.rs`) |
| 3A artist menu tile | built, unverified in the app (`shared/subscribe.rs`) |

## Search: video results (owner picks 2026-12-05)

Mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\search-videos.html`. **Picked 1A 2C 3A**: All / Songs / Videos chips above the search results (Songs = songs only); song and video rows lead their grey line with "Song ·" / "Video ·"; starts on All and the last choice is saved.

| Item | Status |
|---|---|
| `music::Track::video` from ytmusic `TrackKind::Video` | done (`music/src/models.rs`, `youtube/wire.rs`) |
| Search scope in `state::Search` + saved setting | done (`state::Scope`, filtered before the 20-row cap; `StateValues::search_scope`; test `scope_keeps_songs_or_videos`) |
| Chips + subtitle prefix in `views/src/screens/search.rs` | built, clippy + tests clean; not yet seen in the running app |

## Like/dislike in the YouTube Music bar (owner picks 2026-12-05)

Mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\like-dislike.html`. **Picked 1C 2B 3A**: the rating leaves the right group and sits right of the transport (after repeat) with a gap, as an M3 connected pair (two halves 2 px apart, round outer ends, small inner corners, the chosen half filled tonal); liking or disliking pops the icon (~180 ms scale + fading ring, static with reduced motion); below Roomy the rating hides with shuffle and repeat, as today.

| Item | Status |
|---|---|
| Connected pair + move in `views/src/chrome/player_bar/ytm.rs` | done: `ui/src/connected.rs` (`ui::Connected`), a11y test in `ui/tests/a11y_tree.rs`; hides below Roomy (3A) |
| Press pop (reduced motion aware) | done: in `ui::Connected`, gpui animation renders a static frame under reduced motion |
| Visual check in a running app | open (not screenshotted) |

## Whole-codebase review fixes (2026-12-05)

Review findings 1-34 (must / should / nice) fixed in four lanes, pushed together. Checks: fmt, clippy `-D warnings`, all workspace tests, sessions server tests, web check.

| Lane | Status | Commits |
|---|---|---|
| music + ytmusic-rs (mp4 bounds, timeouts, scan panic, stream ranges, atomic writes, FNV ids, solver renewal, dead download API) | done | `03285c8` `c579d9f` `1de92a2` `2ebc505` |
| state (consent opt-in, folder race, scrobble retry queue, save on quit, guest likes, vault key, signed updates, mac asset, uninstall key, PRIVACY.md, dead editable path) | done | `137e6f5` `a3324fe` `58b1d21` `dd4b827` `0da4ba0` |
| views/ui (masked copy, table prune, https release page, plain bios, video tick, dead keys) + like/dislike pair | done | `2489490` `2177004` `83f0a1c` `10702ae` `3ad51e3` |
| release/sessions/web (wrangler bindings, root CI, X-Forwarded-For trust, rate limit, avatar hosts, http caps, socket caps, backtraces) | done | `b60c081` `3bfef82` `7756e56` `681c4c0` |

Open (owner): update signing keypair → secret `MAPLE_UPDATE_SIGNING_KEY` + variable `MAPLE_UPDATE_PUBKEY` (release job fails until set); `TRUSTED_PROXIES` on the sessions host if its proxy is not loopback/private; leftover dead workflows in `apps/desktop/.github/workflows/` (announce, flatpak-bundles, nix, pr-labels, stale, triage) to move or delete; skipped: `origin_tag` per-row count cache (bounded cost, stale-risk), duration extent cache (sources are not reused). Not run in the app yet: search chips, like/dislike pair + pop. Release blockers still open: Linux builds, Windows signing, macOS notarization.

## Website: Fumadocs on TanStack Start (owner 2026-12-05)

Owner picks: **replace apps/web** (landing, docs, changelog, FAQ, themes gallery + worker ported), **TanStack Start**, release fetcher: **browser → GitHub API directly**, picking the right file for the visitor's OS and CPU, falling back to the releases page. Landing preview round: `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\site-landing.html` (design-taste-frontend draw: dark-room / loud-flat-poster / pinned-poster / dense-tiles, palette kept from `ui::Brand`). **Picked 1A 2A 3C**: the dark room (ember-plum field, the live app window is the lit exhibit; lyrics light word by word while a public-domain track plays and the visualizer moves; later sections are lit crops: videos, sessions, themes); one download button filled from the detected OS + CPU with a quiet line of the other files and all releases; light + dark in Maple colours following the system with a toggle (the landing keeps its dark field).

Built on branch `feat/fumadocs-site`, merged to master when the whole site is ported.

| Phase | Status |
|---|---|
| S. Scaffold: TanStack Start + Fumadocs in `apps/web`, Cloudflare Worker target, Maple tokens light/dark, header/footer | done | `4f894db` `b5d3c76` |
| D. Port: 16 docs pages to MDX, changelog from `apps/desktop/CHANGELOG.md`, FAQ, themes gallery + submit + durable objects, search | done (docs, changelog, faq, themes, submit, worker paths, theme workflows). Open: `/themes/shot` and the theme preview render a stand-in window, so `theme-shots.yml` is disabled until the landing app mock is wired in | `905a2ce` `1011712` `8068001` `31486bd` `3aa11a7` |
| L. Landing 1A + release fetcher 2A (dev: GitHub answers cached on disk ~1 h via a dev-only server route, owner request; prod: browser → api.github.com) (taste-skill gate: lint + inspect at 1440/768/390) | done (code) | `3d1e9c2` `01d2dad`; lint 0 FAIL, inspect 0 FAIL at 1440/768/390 on the production build; open: play-while-listening and the live GitHub answer need a manual check (the repo returns 404 for releases/latest until a release is published) |
| T. Type and frame pass on docs, changelog, FAQ, themes | done, superseded by O | `b60870e` |
| O. Overhaul: drop every Sonora asset, Maple's own look (see below) | in progress | |
| R2. Refine round 2 (see below) | in progress | |
| M. Merge: delete the Svelte site, CI web job, deploy check | open |

### Overhaul (owner picks 2026-12-05, mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\site-overhaul.html`)

Owner: "dont reuse sonora assets, use ours". The site was rebranded from the Sonora site, so its cream/plum palette, composer covers and portraits, mosaics, `spectrum.bin`, and the Satie audio, clip and photos all go. Maple's own: the mark and its colours (#ff8a65 #ffb38a #ffd3c2 #e2483f), the app's dark/light themes from `crates/ui/src/theme.rs`, Inter, the lucide icons, the bundled themes in `apps/desktop/assets/themes`, the empty-cover tile, and the timings in `crates/ui/src/motion.rs`.

**Picked 1A 2B 3A 4B 5B:**

| Row | Pick | Status |
|---|---|---|
| 1 Colours | A: the app's own black (#0a0a0a / #171717 / #262626, ink #fafafa), with coral from the mark as the only accent; light mode uses the app's light theme | site tokens done `bde08bb`; landing done `764256e` |
| 2 First screen | B: a real capture of Maple, full width, under a one-line headline. Captures come from the owner (`public/shots/<theme>.webp`); until they exist, the drawn window stands in | done `764256e` (list in `landing/shots.ts`, all null until captures land) |
| 3 Live thing | A: theme chips under the hero apply the bundled themes (real JSON values), crossfading the capture per theme in 200ms; replaces the Satie player | done `764256e` |
| 4 Docs, changelog, FAQ | B: one centred reading column (about 68 characters), 48px title, small sticky index on the right | done `bde08bb` (themes gallery keeps the wide frame; dark code blocks use vesper instead of the violet default) |
| 5 Motion | B: the app's timings: 110ms press at scale 0.97, 200ms colour and theme swaps, section parts rising 10px at 0/60/130/210ms with ease-out-quint once, reduced-motion fallback | done `764256e` |

### Refine round 2 (owner picks 2026-12-05, mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\site-overhaul-v2.html`)

Picked **2A 3B 4B 5B**; row 1 (covers) not picked, so the empty-cover tiles stay. Owner also asked: theme installs open `maple://download/theme?url=<id>` so Maple downloads the theme itself.

| Item | Pick | Status |
|---|---|---|
| Theme download link | `maple://download/theme?url=<id>`: the app fetches `https://v2.youtube-music.app/api/theme/<id>` (id checked, 256 KiB cap, 15 s timeout) and shows the install question; the site serves each theme's file or family JSON at `/api/theme/<id>`. Submissions keep the full `maple://theme/` link so reviewers can try a theme before it is merged | done `f5e792d` `b9a8c05` |
| 2 Download on the first screen | A: the button sits under the sentence; the header's Download is hidden on the landing until the hero scrolls away (its space reserved, 200ms fade) | done `8299aec` |
| 3 Section grounds | B: black throughout, themes band on #171717, "Three steps to a first song" on a full coral field with black ink and a black Download button | done `8299aec` |
| 4 Themes gallery | B: two large previews per row, no card boxes, name and author under each; Install and Download in the preview dialog and on hover/focus | done `5cdb9a6` |
| 5 Footer | B: the mark beside the wordmark across the full width | done `8299aec` |

### Refine round 3 (owner picks 2026-12-05, mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\site-overhaul-v3.html`)

Picked **1B 2B 3B 4B**.

| Row | Pick | Status |
|---|---|---|
| 1 Docs frame | B: the site header over the docs (fumadocs notebook layout, nav on top), the sidebar holds only the docs tree | done `226cf01` |
| 2 End of a docs page | B: previous and next on a tone step, page names at heading size with their description | done `226cf01` (`src/components/docs/page-footer.tsx`) |
| 3 Submitting a theme | B: tone-step fields, no dashed lines; live preview of the Maple window beside the form, faded Maple dark until a file drops, one chip per variant | done `5e84650` |
| 4 Page not found | B: "This page isn't in your library." with the empty-cover tile, a focused search that opens the docs search, Docs / Themes / Home | done `226cf01` |

### Refine round 4 (owner picks 2026-12-05, mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\site-overhaul-v4.html`)

Picked **1B 2B 3B**.

| Row | Pick | Status |
|---|---|---|
| 1 Landing header | B: the same fumadocs header as every page (search, toggle); Download joins it once the hero button scrolls away. The header keeps dark tokens on the always-dark landing | done `42b7ef0` |
| 2 Library section | B: a music-folder pane (`D:\Music`) beside the list, every song chipped Your files / YouTube Music | done `42b7ef0` |
| 3 Sessions panel | B: the panel straight on the page ground, no outer box | done `42b7ef0` |
| Fonts | Self-host Inter: `@fontsource-variable/inter` 5.3.0 on the web (owner approved); the desktop keeps its own `.ttf` files | done `4013865` |

### Refine round 5 (owner picks 2026-12-05, mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\site-overhaul-v6.html`; the first draft `site-overhaul-v5.html` was rejected as too close to the old design)

Picked **1A 2A**.

| Row | Pick | Status |
|---|---|---|
| 1 Hero | A: the page is the player. The mark as the cover, the headline as the title, a full-width seek bar on the page's scroll timeline (elapsed time kept by a small rAF script), Download as the play button. The mockup's "Now playing" label was left out (no eyebrows) | done `9dfc318` |
| 2 Navbar | A: floating #171717 island, 64rem wide, 8px from the top, 14px corners concentric with 8px controls; search as an icon; Download at its end on every page (latest release off the landing). Docs island reordered to match | done `7a06a6f` |

### Landing flow round 6 (owner picks 2026-12-05, mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\site-landing-flow.html`)

Owner: round 5 "looks bad, player doesn't look like a player, navbar not animated". Picked **1A 2A+2C 3B**.

| Row | Pick | Status |
|---|---|---|
| 1 First screen | A: the page is a queue. Maple's real player bar docked at the bottom of the landing; each section is a track (title, "n of 7"), seek = place in the page, previous/next jump sections, Download on the right. Hero = big headline + sentence + Download over the app window | done |
| 2 Navbar motion | A: plain bar at the top that settles into the island once scrolled (background layer, transform/opacity), plus C: a chip that follows the pointer over the links and rests on the current page | done |
| 3 Between sections | B: alternating full-bleed #0a0a0a / #171717 fields, 19px running text in full ink, one section rhythm, pictures revealed with a clip as they arrive | done |

### Scrollbars round 7 (owner picks 2026-12-05, mockup `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\site-scrollbars.html`)

Owner: "use scrollarea for everything instead of native overflow". Picked **1A 2**.

| Row | Pick | Status |
|---|---|---|
| 1 Thumb | A: Maple's own bar (6px pill, 4px inset, no rail, hidden at rest, 35% on hover or scroll, lingers 2s, 55% under the pointer) | done `759ff29` |
| 2 Where | docs code blocks and tables, landing nord.json, submit page boxes, Fumadocs sidebar; Fumadocs' native-only boxes (search list, popovers, code tabs) get a thin bar hidden until hover | done `759ff29` |

## App title bar modes, round 8 (owner picks 2026-12-05: 1B 2B 3B 4B)

Mockup: `F:\tmp\ytm-maple-rs\.superpowers\brainstorm\49960-1796491149\content\app-topbar.html`.
Owner note on 1B: drop the left sidebar toggle. Built as: hidden while the full sidebar shows; it
still appears when the sidebar is closed, folded to the rail or pushed out by a narrow window,
since it is then the only way back.

| Item | Status |
|------|--------|
| 1B sidebar runs to the top: bar's left segment carries the sidebar's colour and edge, no rule under the bar | done (`chrome/title_bar.rs`, `SidebarLeft::column`) |
| 2B player mode: close chevron + "Playing from", tabs in the bar, search icon + fold toggle, see-through bar | done (`chrome/title_bar.rs`, `expanded::tabs`) |
| 3B settings mode: Done + "Settings", settings search, nothing else; rail's "Back to music" row removed | done |
| 4B controls fade in from 4px below, 200ms ease-out, per mode; reduced motion skips it | done, without the outgoing fade and blur (GPUI draws one mode at a time) |
| Manual checks (owner): player mode, settings mode, narrow window toggle, macOS traffic lights over the sidebar top | open |

## UX review fixes (owner 2026-12-05: fix all 31 except 17, page cache)

Debug builds no longer ask GitHub for updates (`7cdf286`).

| Lane | Findings | Status |
|------|----------|--------|
| chrome/router/keys (Sonnet) | 1 bar overflow, 2 right panel in settings, 5 ToggleSidebar action, 6 stale "Playing from", 7 fade only on tabs, 8 leave_settings loop, 13 Escape with open menu, 23 seek in tables, 28 downloads in all modes, 31a session join toast | done |
| ui primitives (Sonnet) | 14 modal focus, 15 button focus, 16 cover retry, 21 input undo, 22 primary selection, 24 reduced-motion scroll, 26 modal scroll reset, 29 scrollbar NaN, 30 IME keys | done (lead: mouse press keeps focus, menu Escape slot cleared on close) |
| playback (Opus) | 3 radio top-up retry, 9 cut stream retry, 10 resume on reconnect, 11 adopt preload, 12 stall cancel, 27 preload retry + state save retry | done (lead: no retry for a track joined but not yet heard); open: pause during a stall still waits up to 20s, a cut song reuses the "limiting playback" toast |
| screens (Sonnet) | 4 empty playlist name, 18 partial loads + error states, 19 history retry, 20 open-folder toasts, 25 confirms, 31b delete counts | done; other locales keep the old one-line delete toast |
| 17 page cache expiry | dropped by owner (app not open for days) | won't do |
