# Contributing to MultiChat Viewer

Thanks for your interest in contributing! Bug reports, feature ideas, translations, and pull requests are all welcome.

## Development Setup

1. Install the latest stable [Rust](https://rustup.rs/) toolchain (2021 edition).
2. On **Linux**, install the native UI & TTS development headers:
   ```bash
   sudo apt-get update && sudo apt-get install -y \
     libspeechd-dev libclang-dev clang pkg-config \
     libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
     libxkbcommon-dev libgtk-3-dev libatk1.0-dev
   ```
3. Preview the UI offline with sample multi-platform messages (no live streams needed):
   ```bash
   cargo run -- --demo
   # Optional flags: --lang en|es, --stats
   ```

## Before Opening a Pull Request

Run all CI checks locally so your PR passes on the first try:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

## Guidelines

- Keep pull requests focused and atomic.
- Add unit tests for new parsers, filters, or serialization logic.
- Respect the networking security boundaries: `https://` allowlisted emote CDNs, explicit timeouts, and localhost-only (`127.0.0.1`) bindings for local features like the OBS overlay.
- Use `egui` vector drawing or standard ASCII/Latin characters rather than raw Unicode emojis so text renders cleanly across Windows, Linux, and macOS.
