# MultiChat Viewer

[![CI](https://github.com/ignx-stack/multichat-viewer/actions/workflows/ci.yml/badge.svg)](https://github.com/ignx-stack/multichat-viewer/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ignx-stack/multichat-viewer)](https://github.com/ignx-stack/multichat-viewer/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-7C3AED.svg)](LICENSE)
[![Rust 2021](https://img.shields.io/badge/Rust-2021-orange.svg)](https://www.rust-lang.org/)

English | [Castellano](README.es.md)

Lightweight desktop app written in Rust (`eframe`/`egui`) to read **Twitch**, **YouTube**, **Kick**, and **TikTok Live** chats in a single window—no login or OAuth keys required.

![MultiChat Viewer — Live Chat (Frutiger Aero)](assets/screenshot-en.png)

## Platform Support

| Feature | Twitch | YouTube Live | Kick | TikTok Live |
| :--- | :---: | :---: | :---: | :---: |
| Live chat & badges (`HOST`, `MOD`) | Yes | Yes | Yes | Yes |
| Reply threads | Yes | — | Yes | — |
| Native emotes & custom emojis | Yes | Yes | Yes | Global |
| Animated GIF & WebP emotes | Yes | Yes | Yes | Yes |
| 7TV / BTTV / FrankerFaceZ emotes | Yes (global + channel) | Global + 7TV/BTTV channel | Global + 7TV channel | Global |
| Channel URL / handle support | `twitch.tv/channel` | `watch?v=…`, `youtu.be/…`, `@handle/live` | `kick.com/channel` (`#chatroom_id` optional) | `tiktok.com/@user/live` |
| Donations / Subs / Gifts | Bits, Subs, Resubs, Gifts | Super Chats, Super Stickers, Memberships | Subs, Resubs, Gifted Subs | Gifts (combos deduplicated) |
| Auto-reconnect with backoff | Yes | Yes | Yes | Yes |

## Highlights

- **Unified live feed & Events tab** with per-platform filter pills, quick **Donations** filter, real-time text/author search, keyword highlighting, compact mode, optional bot-command (`!...`) filtering, and a dedicated **Events** tab for donations, subs, and highlighted messages.
- **OBS Browser Source Overlay Pro**: Enable the local overlay server (`http://127.0.0.1:8787/`) in Settings with 6 selectable themes (`Neon`, `Minimal`, `Compact`, `Frutiger Aero`, `Aqua Night`, `Frosted Aurora`), custom font size, auto-fade timer, top/bottom alignment, platform & donations-only filters, badge/timestamp toggles, and a one-click **Test** alert button. See the step-by-step setup guide in [obs-overlay/README.md](obs-overlay/README.md).
- **Channel presets**: Save named groups of streams and switch entire multistream lineups in one click from the sidebar.
- **Animated emotes**: Decodes animated GIF and WebP emotes (7TV, BTTV, Twitch, Kick) with strict frame/memory caps and a toggle in Settings.
- **Right-click user actions** on any author to copy the message, copy the username, filter by author, or mute the user permanently.
- **Pause & unread counter** so you can read older messages while tracking incoming count (`Paused (+N)`).
- **Session analytics & export**: Total messages, chat velocity (messages/min), unique chatters, donations/subs, platform distribution bar, top 5 active chatters, and one-click export to `.txt` or `.json`.
- **Design Styles & Languages**: 7 built-in design styles — **Frutiger Aero**, **Aqua Night**, **Frosted Aurora**, plus the 4 classic studio themes (`Neon Violet`, `Midnight Slate`, `Cyber Emerald`, `High Contrast`) — with collapsible sidebar and instant **English / Castellano** UI switching.
- **Streamer overlay, Sound Alerts & TTS**: Always-on-Top window pin, Windows per-window opacity slider, built-in sound alert chimes for donations and highlighted keywords (with volume and cooldown controls), and local Text-to-Speech with speed, volume, and instant stop/clear controls.

<details>
<summary>View Classic Dark, Design Style Picker & Session Statistics screenshots</summary>

![MultiChat Viewer — Classic Dark (Neon Violet)](assets/screenshot-dark.png)

![MultiChat Viewer — Design Style Selector](assets/screenshot-styles.png)

![MultiChat Viewer — Session Statistics](assets/screenshot-stats-en.png)

</details>

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+N` | Open Add Stream dialog |
| `Ctrl+K` / `Ctrl+F` | Focus quick filter / URL bar |
| `Ctrl+P` | Pause or resume auto-scroll |
| `Ctrl+,` | Toggle Settings dialog |
| `Esc` | Close open dialog or clear active filter |

## Download

Grab the binary for your OS along with `SHA256SUMS.txt` from [Releases](https://github.com/ignx-stack/multichat-viewer/releases):

- **Windows (x64):** `MultiChat-Viewer-windows-x64.exe`
- **Linux (x86_64):** `MultiChat-Viewer-linux-x64`
- **macOS (Apple Silicon):** `MultiChat-Viewer-macos-arm64`
- **macOS (Intel):** `MultiChat-Viewer-macos-x64`

To verify the checksum on Windows (PowerShell):

```powershell
Get-FileHash .\MultiChat-Viewer-windows-x64.exe -Algorithm SHA256
```

Or on Linux / macOS:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

## Build & Test from Source

Requires [Rust](https://rustup.rs/) (2021 edition). On Linux, see [CONTRIBUTING.md](CONTRIBUTING.md) for the native GTK/speech-dispatcher system packages.

```bash
# Run formatting, unit tests, and Clippy
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings

# Preview the UI offline with sample multi-platform messages
cargo run -- --demo

# Build release binary
cargo build --release
```

The binary is built at `target/release/multichat-viewer-rust.exe` on Windows (`target/release/multichat-viewer-rust` on Linux and macOS).

## Networking & Security

- All outbound connections use `rustls` with `webpki-roots` and explicit connect/request timeouts.
- Emote downloads enforce an `https://` allowlist restricted to official CDN hosts, cap responses at 2 MiB, and limit image decoding to `512x512` (8 MiB decoded buffer cap).
- The optional OBS overlay server is disabled by default, binds strictly to `127.0.0.1` (localhost only), enforces a strict Content Security Policy, and renders all chat content safely without `innerHTML`.
- Saved channels, muted users, and preferences are stored locally in your OS config folder (`dirs::config_dir()`).

## Contributing & Changelog

Contributions are welcome! Check [CONTRIBUTING.md](CONTRIBUTING.md) to get started and [CHANGELOG.md](CHANGELOG.md) for release history.

## License

[MIT](LICENSE)
