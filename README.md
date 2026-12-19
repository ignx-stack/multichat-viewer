# MultiChat Viewer

English | [Español](README.es.md)

Desktop app written in Rust (`eframe`/`egui`) to read Twitch, YouTube, and Kick live chats in a single window.

## What it does

Paste a Twitch channel, YouTube live link, or Kick URL to merge incoming chats into one feed. Messages show platform badges, native emotes, and third-party emotes from 7TV, BTTV, and FrankerFaceZ.

You can filter messages by platform or search text, keep the window pinned on top, adjust window opacity on Windows, highlight keywords, skip bot commands (`!...`), and turn on local Text-to-Speech for all messages or only donations and subscriptions.

## Download

Grab `MultiChat-Viewer-windows-x64.exe` and `SHA256SUMS.txt` from [Releases](https://github.com/ignx-stack/multichat-viewer/releases).

To check the file hash in PowerShell:

```powershell
Get-FileHash .\MultiChat-Viewer-windows-x64.exe -Algorithm SHA256
```

## Build from source

Requires [Rust](https://rustup.rs/) (2021 edition):

```bash
cargo build --release
```

The binary is built at `target/release/multichat-viewer-rust.exe` on Windows (`target/release/multichat-viewer-rust` on Linux and macOS).

## Networking and storage

Connections use `rustls` with `webpki-roots` and explicit timeouts. Emote downloads only allow `https://` URLs on official CDN hosts, cap files at 2 MiB, and restrict image decoding to `512x512`. Saved channels and preferences live in your OS config folder (`dirs::config_dir()`).

## License

[MIT](LICENSE)
