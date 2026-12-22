# Changelog

All notable changes to **MultiChat Viewer** are documented in this file.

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
