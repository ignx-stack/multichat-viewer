# MultiChat Viewer

[![CI](https://github.com/ignx-stack/multichat-viewer/actions/workflows/ci.yml/badge.svg)](https://github.com/ignx-stack/multichat-viewer/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ignx-stack/multichat-viewer)](https://github.com/ignx-stack/multichat-viewer/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-7C3AED.svg)](LICENSE)
[![Rust 2021](https://img.shields.io/badge/Rust-2021-orange.svg)](https://www.rust-lang.org/)

[English](README.md) | Español

Aplicación de escritorio ligera escrita en Rust (`eframe`/`egui`) para leer los chats en directo de **Twitch**, **YouTube** y **Kick** en una sola ventana, sin iniciar sesión ni configurar claves OAuth.

![MultiChat Viewer](assets/screenshot.png)

## Soporte por plataforma

| Función | Twitch | YouTube Live | Kick |
| :--- | :---: | :---: | :---: |
| Chat en vivo e insignias (`HOST`, `MOD`) | Sí | Sí | Sí |
| Respuestas citadas | Sí | — | Sí |
| Emotes nativos y emojis personalizados | Sí | Sí | Sí |
| Emotes 7TV / BTTV / FrankerFaceZ | Sí (globales + canal) | Globales | Globales |
| Donaciones / Subs / Membresías | Bits, Subs, Resubs, Regalos | Super Chats, Super Stickers, Membresías | Subs, Resubs, Subs regaladas |
| Reconexión automática con backoff | Sí | Polling continuo | Sí |

## Características principales

- **Feed unificado** con filtros por plataforma, búsqueda en tiempo real por texto o usuario, resaltado de palabras clave y opción para ocultar comandos de bots (`!...`).
- **Menú contextual en usuarios** (clic derecho sobre el nombre) para copiar mensaje, copiar usuario, filtrar por usuario o silenciarlo.
- **Pausa con contador de no leídos** para leer mensajes antiguos sin perder el ritmo (`Pausado (+N)`).
- **Estadísticas de sesión** con total de mensajes, velocidad de chat (mensajes/min), usuarios únicos, donaciones/subs, barra de distribución por plataforma y top 5 usuarios más activos.
- **Modo overlay**: ventana siempre encima, control de opacidad en Windows y lectura por voz (TTS) local para todo el chat o solo donaciones y suscripciones.

## Atajos de teclado

| Atajo | Acción |
| :--- | :--- |
| `Ctrl+N` | Abrir ventana de Añadir Stream |
| `Ctrl+K` / `Ctrl+F` | Enfocar barra de filtro / URL rápida |
| `Ctrl+P` | Pausar o reanudar auto-scroll |
| `Ctrl+,` | Abrir o cerrar Configuración |
| `Esc` | Cerrar ventana abierta o limpiar filtro activo |

## Descarga

Descarga `MultiChat-Viewer-windows-x64.exe` junto a `SHA256SUMS.txt` desde [Releases](https://github.com/ignx-stack/multichat-viewer/releases).

Para verificar el archivo en PowerShell:

```powershell
Get-FileHash .\MultiChat-Viewer-windows-x64.exe -Algorithm SHA256
```

## Compilar y probar desde el código fuente

Necesitas [Rust](https://rustup.rs/) (edición 2021):

```bash
# Ejecutar tests unitarios y Clippy
cargo test
cargo clippy --all-targets -- -D warnings

# Probar la interfaz sin conexión con mensajes de ejemplo
cargo run -- --demo

# Compilar binario release
cargo build --release
```

El ejecutable queda en `target/release/multichat-viewer-rust.exe` en Windows (`target/release/multichat-viewer-rust` en Linux y macOS).

## Red y seguridad

- Todas las conexiones usan `rustls` con `webpki-roots` y timeouts explícitos.
- Las imágenes de emotes solo se descargan por `https://` desde una lista blanca de CDNs oficiales, con límite de 2 MiB por archivo y `512x512` al decodificar (8 MiB máximo en memoria).
- Los canales guardados, usuarios silenciados y ajustes se guardan localmente en la carpeta de configuración del sistema (`dirs::config_dir()`).

## Licencia

[MIT](LICENSE)
