# MultiChat Viewer

[![CI](https://github.com/ignx-stack/multichat-viewer/actions/workflows/ci.yml/badge.svg)](https://github.com/ignx-stack/multichat-viewer/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ignx-stack/multichat-viewer)](https://github.com/ignx-stack/multichat-viewer/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-7C3AED.svg)](LICENSE)
[![Rust 2021](https://img.shields.io/badge/Rust-2021-orange.svg)](https://www.rust-lang.org/)

English | [Español](README.es.md)

Lightweight desktop app written in Rust (`eframe`/`egui`) to read **Twitch**, **YouTube**, and **Kick** live chats in a single dark-mode window—no login or OAuth keys required.

![MultiChat Viewer](assets/screenshot.png)

## Platform Support

| Feature | Twitch | YouTube Live | Kick |
| :--- | :---: | :---: | :---: |
| Live chat & badges (`HOST`, `MOD`) | Yes | Yes | Yes |
| Reply threads | Yes | — | Yes |
| Native emotes & custom emojis | Yes | Yes | Yes |
| 7TV / BTTV / FrankerFaceZ emotes | Yes (global + channel) | Global | Global |
| Donations / Subs / Memberships | Bits, Subs, Resubs, Gifts | Super Chats, Super Stickers, Memberships | Subs, Resubs, Gifted Subs |
| Auto-reconnect with backoff | Yes | Continuous polling | Yes |

## Highlights

- **Unified live feed** with per-platform filter pills, real-time text/author search, keyword highlighting, and optional bot-command (`!...`) filtering.
- **Right-click user actions** on any author to copy the message, copy the username, filter by author, or mute the user permanently.
- **Pause & unread counter** so you can read older messages while tracking incoming count (`Pausado (+N)`).
- **Session analytics** showing total messages, chat velocity (messages/min), unique chatters, donations/subs, platform distribution bar, and top 5 active chatters.
- **Streamer overlay options**: Always-on-Top window pin, Windows per-window opacity slider, and local Text-to-Speech (all messages or donations/subs only).

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+N` | Open Add Stream dialog |
| `Ctrl+K` / `Ctrl+F` | Focus quick filter / URL bar |
| `Ctrl+P` | Pause or resume auto-scroll |
| `Ctrl+,` | Toggle Settings dialog |
| `Esc` | Close open dialog or clear active filter |

## Download

Grab `MultiChat-Viewer-windows-x64.exe` and `SHA256SUMS.txt` from [Releases](https://github.com/ignx-stack/multichat-viewer/releases).

To verify the checksum in PowerShell:

```powershell
Get-FileHash .\MultiChat-Viewer-windows-x64.exe -Algorithm SHA256
```

## Build & Test from Source

Requires [Rust](https://rustup.rs/) (2021 edition):

```bash
# Run unit tests and lints
cargo test
cargo clippy --all-targets -- -D warnings

# Preview the UI offline with sample multi-platform messages
cargo run -- --demo

# Build release binary
cargo build --release
```

The binary is built at `target/release/multichat-viewer-rust.exe` on Windows (`target/release/multichat-viewer-rust` on Linux and macOS).

## Networking & Security

- All connections use `rustls` with `webpki-roots` and explicit connect/request timeouts.
- Emote downloads enforce an `https://` allowlist restricted to official CDN hosts, cap responses at 2 MiB, and limit image decoding to `512x512` (8 MiB decoded buffer cap).
- Saved channels, muted users, and preferences are stored locally in your OS config folder (`dirs::config_dir()`).

## License

[MIT](LICENSE)
