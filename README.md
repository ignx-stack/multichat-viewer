# MultiChat Viewer (Rust)

**English** | [Español](README.es.md)

A fast, lightweight native multi-platform live chat viewer for **Twitch**, **YouTube**, and **Kick**, built in Rust with `eframe`/`egui` and a neon dark UI.

## Features

- **Unified multistream chat:** Connect to live chats from Twitch, YouTube, and Kick simultaneously in one window.
- **Emote support:** Native Twitch, YouTube, and Kick emotes plus 7TV, BetterTTV (BTTV), and FrankerFaceZ (FFZ).
- **Neon multistream UI:** Sidebar with live status & session stats, color-coded platform message cards, and quick platform/text filters.
- **Streamer utilities:**
  - *Always on top* and adjustable window opacity (Windows).
  - Optional Text-to-Speech (TTS) for all messages or donations/subscriptions only.
  - Custom keyword highlighting and bot command filtering (`!...`).

## Download (Windows)

Download the precompiled executable (`MultiChat-Viewer-windows-x64.exe`) along with its `SHA256SUMS.txt` checksum from the **[Releases](https://github.com/ignx-stack/multichat-viewer/releases)** page.

Verify integrity in PowerShell:
```powershell
Get-FileHash .\MultiChat-Viewer-windows-x64.exe -Algorithm SHA256
```

## Build from Source

Requirements: [Rust](https://rustup.rs/) (2021 edition).

```bash
cargo build --release
```

The optimized binary is written to `target/release/multichat-viewer-rust.exe` (Windows) or `target/release/multichat-viewer-rust` (Linux/macOS).

## Publishing a New Release

Pushing a version tag prefixed with `v` automatically triggers GitHub Actions to run Clippy, compile the Windows release `.exe`, generate `SHA256SUMS.txt`, and publish a GitHub Release:

```bash
git tag v0.2.0
git push origin v0.2.0
```

## Security

- All network requests use TLS (`rustls` with `webpki-roots`) and explicit connection/request timeouts.
- Emote downloads enforce `https://`, a strict allowlist of official CDNs, a 2 MiB file size cap, and max image decode limits (`512x512`).
- Local configuration is stored in the user's OS config directory (`dirs::config_dir()`), never inside the repository.

## License

Licensed under the [MIT License](LICENSE).
