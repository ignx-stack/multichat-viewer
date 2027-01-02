# Changelog

All notable changes to **MultiChat Viewer** are documented in this file.

## [0.6.0] - 2027-01-02

### Added
- **TikTok Live support (`src/services/tiktok.rs`)**: Added login-free TikTok Live chat and gift reading (`tiktok.com/@user/live`) with `HOST`/`MOD` badges, combo gift deduplication, automatic `ttwid` + SSR profile fallback when `api-live/user/room` returns `HTTP 403`, and full integration across header counters, filter pills, Statistics, Events, and the OBS Overlay (`?platform=tiktok`).

### Changed
- **Updated app icon (`assets/icon.png`, `assets/icon.ico`, `build.rs`)**: Redesigned the icon to showcase all 4 login-free platforms (**YouTube**, **Twitch**, **Kick**, and **TikTok Live**) and added `cargo:rerun-if-changed=assets/icon.ico` in `build.rs` so Windows icon resource updates are never stale.
- **Linux CI/Release dependencies**: Added `libssl-dev` for `native-tls` compatibility on Ubuntu runners and documented all 4 zero-login platforms in `README.md` / `README.es.md` and `obs-overlay/README.{md,es.md}`.

## [0.5.0] - 2027-01-02

### Added
- **Events & Highlights tab (`src/app/events.rs`)**: Added a dedicated sidebar view with live counter and category filters (`All`, `Donations / Subs`, `Highlights`) showing donations, subscriptions, and keyword-highlighted messages newest-first with right-click context actions.
- **Configurable sound alerts (`src/sound_worker.rs`)**: Added a zero-dependency pure-Rust PCM WAV chime worker with distinct tones for donations/subs and highlighted keywords, volume slider, cooldown (`0–60s`), separate toggles, and a **Test sound** button in Settings.
- **OBS Overlay v2 (`obs-overlay/index.html`, `obs-overlay/server.rs`)**: Added `Aqua Night` and `Frosted Aurora` overlay themes, top/bottom alignment (`?align=top`), donations-only filter (`?donations=1`), and single-platform filter (`?platform=twitch|youtube|kick`), all wired into Settings and the URL builder.
- **YouTube channel emotes (`src/emotes.rs`, `src/services/youtube.rs`)**: Extracted YouTube `channelId` from live chat HTML to load per-channel **7TV** and **BTTV** emotes automatically.
- **macOS CI & Release builds (`.github/workflows/ci.yml`, `.github/workflows/release.yml`)**: Added `macos-latest` (`MultiChat-Viewer-macos-arm64`) to CI checks and GitHub Release artifacts.

### Changed
- **Modularized `src/app/`**: Split the 3,630-line `src/app.rs` into focused submodules (`mod.rs`, `chat.rs`, `events.rs`, `stats.rs`, `modals.rs`, `demo.rs`, `widgets.rs`, `config.rs`) with added config-clamping regression tests.
- **Updated dependencies (`Cargo.lock`)**: Updated semver-compatible crates (`tokio 1.55`, `jiff 1.2`, `serde_json`, `uuid`, `flate2`, etc.) while preserving 0 RustSec advisories.

## [0.4.1] - 2026-12-30

### Changed
- **WCAG AA contrast & theme polish (`src/theme.rs`, `src/utils.rs`)**: Enforced >= 4.5:1 contrast across all 7 UI themes (`accent_text`, `text_primary`, `text_secondary`, `danger`, `donation_pill_fg`), added automatic `contrast_text_for(bg)` foreground selection for colored buttons, tinted window/button shadows per theme palette, replaced hard mid-element gloss seams with smooth vertical gradients, and added ordered Bayer 4x4 dithering on procedural backdrops.
- **Keyboard focus, single-line controls & typography (`src/theme.rs`, `src/app.rs`, `src/i18n.rs`)**: Added visible Tab focus rings (`paint_focus_ring`) on custom widgets, prevented button text wrapping (`TextWrapMode::Extend`), bumped minimum small-text sizes (`>= 10–11pt`), enforced uniform `26px` platform badge widths, and replaced silent URL failures and red-dot-only stream errors with explicit inline error banners and status labels.
- **OBS Overlay polish (`obs-overlay/index.html`, `obs-overlay/server.rs`)**: Added Open Graph / favicon metadata serving `/icon.png` (with `'self'` in CSP `img-src`), dark-theme luminance lifting in `readableAuthorColor`, WCAG-compliant `Frutiger Aero` badges, slashed zeros (`tabular-nums slashed-zero`), isolated group fade (`isolation: isolate`), `prefers-reduced-motion` support, emote space reservation to prevent layout shift, colored donation shadows, and `hanging-punctuation`.

### Fixed
- **Glass chrome bevel alignment (`src/app.rs`)**: Painted `paint_glass_chrome` on each panel and modal's final outer `response.rect` instead of inner `ui.max_rect()`, eliminating ghost bevel frames below *Add Stream* and bevel lines cutting through headers and modals in `Frutiger Aero`, `Aqua Night`, and `Frosted Aurora`.
- **Layout alignment & clipping (`src/app.rs`, `src/theme.rs`)**: Fixed `TextEdit` margin overflow on the bottom quick-input bar and *Add Stream* preset row, aligned Statistics KPI cards flush with full-width cards below, prevented *Settings → Appearance* from clipping the window opacity slider, restored rounded-square checkboxes, added subtle rims to dark theme swatch dots, and reserved fixed-size emote placeholders while loading (plus 60fps animated emote repaints).

## [0.4.0] - 2026-12-28

### Added
- **Multi-style UI engine (`src/theme.rs`)**: Added **Frutiger Aero** (luminous cerulean sky, aqua-mint waves, translucent bubbles, frosted glass cards, glossy Aqua gel buttons, and gem platform badges), **Aqua Night** (dark glossy Frutiger Aero variant), and **Frosted Aurora** (dark glassmorphism), while preserving all 4 classic studio themes (`Neon Violet`, `Midnight Slate`, `Cyber Emerald`, `High Contrast`).
- **Frutiger Aero OBS Overlay**: Added `?theme=frutiger_aero` (`ObsOverlayTheme::FrutigerAero`) with translucent frosted cards, glossy top sheen, and automatic light-background username contrast adjustment.
- **Visual design-style selector & tabbed Settings**: Split Settings into 4 tabs (**Appearance**, **Chat**, **Voice (TTS)**, **OBS Overlay**) with miniature theme preview cards, plus a 1-click theme cycle pill in the sidebar and `--theme <name>` CLI flag.
- **Collapsible sidebar**: Added a manual collapse/expand toggle and automatic compact icon sidebar below `760px` width, with vector-painted navigation and send icons.

### Changed
- **Adaptive username & donation contrast**: Replaced dark-only luminance lifting with `readable_author_color_for_bg(hex, light_bg)` so bright author colors remain legible on light Frutiger Aero surfaces, and redesigned donation badges for crisp contrast across all themes.
- **Header & chat ergonomics**: Made header platform counters (`TW` / `YT` / `K`) clickable filter shortcuts, hid redundant channel chips on the Statistics tab, added an active search-filter clear chip, improved reply indentation, and updated Spanish UI/docs terminology to **Castellano**.
- **Localized demo & README screenshots**: Localized `--demo` messages for English and Castellano and added dedicated screenshots for both `README.md` and `README.es.md`.

## [0.3.4] - 2026-12-26

### Added
- **Studio UI & OBS Overlay redesign**: Layered obsidian palettes across all 4 themes, left-accent sidebar navigation, clean alternating chat feed rows with 3px left accent bars for donations/highlights, vector reply bars, contextual chat-only bottom bar, refined Statistics KPI cards with proportional Top 5 bars, and matching glassmorphic OBS overlay cards with per-platform left stripes.
- **1-click Kick channel helper**: When Kick's web API returns `HTTP 403`, a **Connect / Resolver** modal opens the channel endpoint in the user's browser and auto-extracts the `chatroom_id` from pasted raw JSON, Firefox/Edge JSON viewer tree output, or numeric IDs (`kick.com/<channel>#<chatroom_id>` and `?chatroom=<id>`).
- **Dynamic Kick Pusher negotiation**: Replaced Kick's revoked static Pusher key with dynamic negotiation via `web.kick.com/api/v1/realtime/channels/{id}/chat/connection` plus `pusher:error` handling and strict credential validation.

### Fixed
- **Dark-mode username contrast**: Added `readable_author_color` luma lifting and a higher-contrast fallback color palette so dark Twitch/Kick author colors remain legible on dark surfaces.
- **Modal & narrow-window ergonomics**: Added dark modal backdrop scrims, custom studio modal headers, bounded scroll areas for large pastes, fixed double-active sidebar state, and hid redundant header counters below `560px` width to prevent header overlap.
- Updated `README` screenshots (`assets/screenshot.png`, `assets/screenshot-stats.png`) and `.gitignore` (`.agents/`).

## [0.3.3] - 2026-12-25

### Security
- **Eliminated transitive `quick-xml 0.30.0` vulnerabilities** (`RUSTSEC-2026-0194`, `RUSTSEC-2026-0195`) and removed 59 unused transitive crates by disabling `eframe`'s unused `accesskit` feature (keeping native `default_fonts`, `glow`, `wayland`, `x11`).
- **Migrated from unmaintained `chrono`** (`RUSTSEC-2026-0543`) to `jiff 1.1.1` (`ZonedDateTime`).

### Changed
- Replaced `rustsec/audit-check@v2` in CI with native `cargo-audit` (`taiki-e/install-action@cargo-audit`) running with read-only permissions.
- Upgraded GitHub Actions (`checkout@v7`, `upload-artifact@v7`, `download-artifact@v8`, `action-gh-release@v3`) for Node.js 24 compatibility.

## [0.3.2] - 2026-12-24

### Security
- **Animated image decoder hardening**: Validate dimensions and enforce `image::Limits` before allocating frames in `GifDecoder` and `WebPDecoder` to prevent oversized animated emote decompression bombs.
- **OBS overlay server hardening**: Enforce strict `Host` and `Origin` loopback header validation (mitigating DNS rebinding), cap concurrent TCP/SSE connections (`32`), restrict CSP `img-src` to `ALLOWED_EMOTE_HOSTS`, and add `Referrer-Policy: no-referrer` and `X-Content-Type-Options: nosniff`.
- **Emote flood & memory resilience**: Cap concurrent emote downloads (`12`), limit emotes tokenized per message (`24`), switch emote cache eviction to LRU, bound the app event channel (`2048` with reserved control slots), and cap API HTTP response sizes.
- **Input & export sanitization**: Validate author colors strictly to `#RRGGBB`, sanitize `\r`/`\n` in `.txt` chat exports (preventing log-line forging), prevent same-second export file overwrites with `create_new`, and strip XML/SSML `<...>` tags from TTS text.
- **CI/CD hardening**: Scope `contents: write` strictly to the `publish` job in `release.yml`, validate manual release tags, and add `rustsec/audit-check` to CI.

### Fixed
- **Twitch `ROOMSTATE` parser bug**: Match the parsed IRC command instead of substring `contains(" ROOMSTATE ")` so chat messages mentioning `ROOMSTATE` are no longer dropped or re-triggering channel emote API requests; fixed single-pass `unescape_tag` and `PING` sanitization.
- **YouTube live chat resilience**: Added automatic reconnect with exponential backoff and clamped `timeoutMs` (`1s–60s`) to prevent tight polling loops.
- **TTS Stop reliability**: Replaced the TTS channel with a `Mutex<VecDeque>` + `Condvar` queue so **Stop / clear queue** always succeeds even under chat spam.
- **Config persistence & validation**: Atomic `config.json` writes via temporary file rename and strict bounds/finiteness validation on load (including window opacity).
- **URL parser & performance**: Prioritized explicit stream URLs before plain channel fallbacks, anchored YouTube URL regex, and cached `Arc<HashMap>` per channel in `EmoteStore`.

## [0.3.1] - 2026-12-22

### Changed
- Extracted the local OBS Browser Source overlay into a dedicated `obs-overlay/` directory (`server.rs`, `index.html`, and bilingual English/Spanish OBS Studio setup guides).
- Streamlined GitHub Actions CI and Release matrices to Windows (`x64`) and Linux (`x86_64`) for reliable, fast automated releases.

## [0.3.0] - 2026-12-21

### Added
- **YouTube `@handle/live` support**: Paste `youtube.com/@channel/live` or `youtube.com/@channel` directly without copying the 11-character video ID.
- **7TV channel emotes for Kick**: Automatically resolves the Kick channel `user_id` and loads its channel-specific 7TV emote set.
- **Animated GIF & WebP emotes**: Multi-frame decoding with strict safety caps (max 48 frames, 12 MiB decoded RGBA, `512x512` dimensions) and an in-app animation toggle.
- **OBS Overlay Pro**: Customizable overlay styles (`Neon`, `Minimal`, `Compact`), font size, auto-fade timer (`0–300s`), badge/timestamp toggles, live URL builder, and one-click **Test** alert button.
- **UI themes & compact mode**: Switch between `Neon Violet`, `Midnight Slate`, `Cyber Emerald`, and `High Contrast`, plus a compact chat density option.
- **Advanced TTS controls**: Speed (`0.5x–2.0x`), volume slider, and instant **Stop / clear queue** button.
- **Channel presets**: Save groups of streams and switch between them in one click from the sidebar or Add Stream dialog.

## [0.2.0] - 2026-12-21

### Added
- **Cross-platform CI & Releases**: Automated builds and SHA256 checksums for Windows (`x64`), Linux (`x86_64`), and macOS (`arm64`), plus `cargo fmt --check` in CI.
- **English / Spanish UI toggle**: Instant in-app language switcher persisted in config (`src/i18n.rs`), plus `--lang en|es` CLI flag.
- **Local OBS Browser Source Overlay**: Optional localhost-only (`127.0.0.1`) HTTP + SSE server (`src/obs_overlay.rs`) serving a transparent chat overlay for OBS Studio with live badges, colors, emotes, and Super Chats.
- **Chat session export**: One-click export of the current session chat to `.txt` or `.json` (`src/export.rs`).
- **Quick Donations filter**: Filter pill next to platform selectors to show only donations, Bits, Super Chats, memberships, and subscriptions.
- **Open-source community files**: `CONTRIBUTING.md`, `CHANGELOG.md`, and GitHub Issue / Pull Request templates.

### Fixed
- Replaced Unicode circle glyphs with vector-painted status dots to prevent missing-glyph squares on default fonts.
- Fixed header platform counter alignment to prevent overlap with the title.

## [0.1.2] - 2026-12-20

### Added
- Automatic WebSocket reconnect with exponential backoff (2s–30s) for Twitch and Kick, plus manual **Retry** button.
- Support for YouTube Super Chats, Super Stickers, and Memberships, and Kick Subscriptions & Gifted Subscriptions.
- Session analytics: messages/min velocity, unique chatters, donations/subs count, platform distribution bar, and top 5 active chatters.
- Keyboard shortcuts (`Ctrl+N`, `Ctrl+K`/`Ctrl+F`, `Ctrl+P`, `Ctrl+,`, `Esc`), unread counter when paused, and right-click user context menu (copy, filter, mute).
- Offline UI preview mode (`--demo`) and parser unit test suite in CI.

## [0.1.1] - 2026-12-20

### Changed
- Added English default README and Spanish `README.es.md`.
- Removed dead code and unrenderable UI emojis, added initial unit tests.

## [0.1.0] - 2026-12-20

### Added
- Initial Rust (`eframe`/`egui`) release supporting Twitch, YouTube Live, and Kick chats with 7TV/BTTV/FFZ emotes, window opacity on Windows, Always-on-Top, and local TTS.
