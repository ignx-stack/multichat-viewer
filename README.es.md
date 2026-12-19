# MultiChat Viewer

[English](README.md) | Español

Aplicación de escritorio en Rust (`eframe`/`egui`) para leer los chats en directo de Twitch, YouTube y Kick en una sola ventana.

## Qué hace

Pega un canal de Twitch, un enlace en directo de YouTube o una URL de Kick para juntar los mensajes en un único hilo. Cada mensaje muestra su plataforma, los emotes nativos y los emotes de 7TV, BTTV y FrankerFaceZ.

Incluye filtros por plataforma o texto, ventana siempre encima, ajuste de opacidad en Windows, resaltado de palabras, exclusión de comandos de bots (`!...`) y lectura por voz (TTS) para todo el chat o solo para donaciones y suscripciones.

## Descarga

Descarga `MultiChat-Viewer-windows-x64.exe` junto a `SHA256SUMS.txt` desde [Releases](https://github.com/ignx-stack/multichat-viewer/releases).

Para verificar el archivo en PowerShell:

```powershell
Get-FileHash .\MultiChat-Viewer-windows-x64.exe -Algorithm SHA256
```

## Compilar desde el código fuente

Necesitas [Rust](https://rustup.rs/) (edición 2021):

```bash
cargo build --release
```

El ejecutable queda en `target/release/multichat-viewer-rust.exe` en Windows (`target/release/multichat-viewer-rust` en Linux y macOS).

## Red y configuración

Las conexiones usan `rustls` con `webpki-roots` y timeouts definidos. Las imágenes de emotes solo se descargan por `https://` desde los CDNs oficiales, con un límite de 2 MiB por archivo y `512x512` al decodificar. Los canales guardados y ajustes se escriben en la carpeta de configuración del sistema (`dirs::config_dir()`).

## Licencia

[MIT](LICENSE)
