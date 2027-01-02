# MultiChat Viewer

[![CI](https://github.com/ignx-stack/multichat-viewer/actions/workflows/ci.yml/badge.svg)](https://github.com/ignx-stack/multichat-viewer/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ignx-stack/multichat-viewer)](https://github.com/ignx-stack/multichat-viewer/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-7C3AED.svg)](LICENSE)
[![Rust 2021](https://img.shields.io/badge/Rust-2021-orange.svg)](https://www.rust-lang.org/)

[English](README.md) | Castellano

Aplicación de escritorio ligera escrita en Rust (`eframe`/`egui`) para leer los chats en directo de **Twitch**, **YouTube**, **Kick** y **TikTok Live** en una sola ventana, sin iniciar sesión ni configurar claves OAuth.

![MultiChat Viewer — Chat en vivo (Frutiger Aero)](assets/screenshot-es.png)

## Soporte por plataforma

| Función | Twitch | YouTube Live | Kick | TikTok Live |
| :--- | :---: | :---: | :---: | :---: |
| Chat en vivo e insignias (`HOST`, `MOD`) | Sí | Sí | Sí | Sí |
| Respuestas citadas | Sí | — | Sí | — |
| Emotes nativos y emojis personalizados | Sí | Sí | Sí | Globales |
| Emotes animados GIF y WebP | Sí | Sí | Sí | Sí |
| Emotes 7TV / BTTV / FrankerFaceZ | Sí (globales + canal) | Globales + 7TV/BTTV canal | Globales + 7TV canal | Globales |
| URLs y handles soportados | `twitch.tv/canal` | `watch?v=…`, `youtu.be/…`, `@canal/live` | `kick.com/canal` (`#chatroom_id` opcional) | `tiktok.com/@usuario/live` |
| Donaciones / Subs / Regalos | Bits, Subs, Resubs, Regalos | Super Chats, Super Stickers, Membresías | Subs, Resubs, Subs regaladas | Regalos (combos agrupados) |
| Reconexión automática con backoff | Sí | Sí | Sí | Sí |

## Características principales

- **Feed unificado y pestaña de Eventos** con filtros por plataforma, filtro rápido de **Donaciones**, búsqueda en tiempo real por texto o usuario, resaltado de palabras clave, modo compacto, opción para ocultar comandos de bots (`!...`) y una pestaña dedicada de **Eventos** para donaciones, subs y mensajes destacados.
- **OBS Browser Source Overlay Pro**: Activa el servidor local opcional (`http://127.0.0.1:8787/`) en Configuración con 6 estilos (`Neon`, `Minimal`, `Compact`, `Frutiger Aero`, `Aqua Night`, `Frosted Aurora`), tamaño de fuente, auto-desaparición (`fade`), alineación superior/inferior, filtros por plataforma o solo donaciones, badges/hora y botón **Probar** para previsualizar alertas al instante en OBS Studio. Consulta la guía paso a paso en [obs-overlay/README.es.md](obs-overlay/README.es.md).
- **Perfiles de canales (Presets)**: Guarda grupos de streams con nombre y cambia entre ellos con un solo clic desde la barra lateral.
- **Emotes animados**: Decodificación de emotes GIF y WebP (7TV, BTTV, Twitch, Kick) con límites estrictos de frames/memoria y opción para pausarlos.
- **Menú contextual en usuarios** (clic derecho sobre el nombre) para copiar mensaje, copiar usuario, filtrar por usuario o silenciarlo.
- **Pausa con contador de no leídos** para leer mensajes antiguos sin perder el ritmo (`Pausado (+N)`).
- **Estadísticas de sesión y exportación**: total de mensajes, velocidad de chat (mensajes/min), usuarios únicos, donaciones/subs, barra de distribución por plataforma, top 5 usuarios más activos y exportación a `.txt` o `.json` con un clic.
- **Estilos de diseño e idioma**: 7 estilos integrados — **Frutiger Aero**, **Aqua Night**, **Frosted Aurora** y los 4 temas clásicos (`Neon Violet`, `Midnight Slate`, `Cyber Emerald`, `High Contrast`) — con barra lateral plegable y cambio en vivo **English / Castellano**.
- **Modo overlay, alertas sonoras y TTS**: ventana siempre encima, control de opacidad en Windows, alertas sonoras integradas para donaciones y palabras destacadas (con volumen y cooldown) y lectura por voz (TTS) local con controles de velocidad, volumen y botón de parada inmediata.

<details>
<summary>Ver capturas de Studio Clásico, Selector de estilos y Estadísticas de sesión</summary>

![MultiChat Viewer — Studio Clásico (Neon Violet)](assets/screenshot-dark-es.png)

![MultiChat Viewer — Selector de estilos de diseño](assets/screenshot-styles-es.png)

![MultiChat Viewer — Estadísticas de sesión](assets/screenshot-stats-es.png)

</details>

## Atajos de teclado

| Atajo | Acción |
| :--- | :--- |
| `Ctrl+N` | Abrir ventana de Añadir Stream |
| `Ctrl+K` / `Ctrl+F` | Enfocar barra de filtro / URL rápida |
| `Ctrl+P` | Pausar o reanudar auto-scroll |
| `Ctrl+,` | Abrir o cerrar Configuración |
| `Esc` | Cerrar ventana abierta o limpiar filtro activo |

## Descarga

Descarga el binario para tu sistema operativo junto a `SHA256SUMS.txt` desde [Releases](https://github.com/ignx-stack/multichat-viewer/releases):

- **Windows (x64):** `MultiChat-Viewer-windows-x64.exe`
- **Linux (x86_64):** `MultiChat-Viewer-linux-x64`
- **macOS (Apple Silicon):** `MultiChat-Viewer-macos-arm64`
- **macOS (Intel):** `MultiChat-Viewer-macos-x64`

Para verificar el archivo en Windows (PowerShell):

```powershell
Get-FileHash .\MultiChat-Viewer-windows-x64.exe -Algorithm SHA256
```

O en Linux / macOS:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

## Compilar y probar desde el código fuente

Necesitas [Rust](https://rustup.rs/) (edición 2021). En Linux, consulta [CONTRIBUTING.md](CONTRIBUTING.md) para ver los paquetes del sistema necesarios.

```bash
# Comprobar formato, tests unitarios y Clippy
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings

# Probar la interfaz sin conexión con mensajes de ejemplo
cargo run -- --demo

# Compilar binario release
cargo build --release
```

El ejecutable queda en `target/release/multichat-viewer-rust.exe` en Windows (`target/release/multichat-viewer-rust` en Linux y macOS).

## Red y seguridad

- Todas las conexiones salientes usan `rustls` con `webpki-roots` y timeouts explícitos.
- Las imágenes de emotes solo se descargan por `https://` desde una lista blanca de CDNs oficiales, con límite de 2 MiB por archivo y `512x512` al decodificar (8 MiB máximo en memoria).
- El servidor de overlay para OBS viene desactivado por defecto, escucha exclusivamente en `127.0.0.1` (solo local), aplica Content Security Policy estricta y renderiza todo el chat de forma segura sin `innerHTML`.
- Los canales guardados, usuarios silenciados y ajustes se guardan localmente en la carpeta de configuración del sistema (`dirs::config_dir()`).

## Contribuir y Changelog

Las contribuciones son bienvenidas. Consulta [CONTRIBUTING.md](CONTRIBUTING.md) para empezar y [CHANGELOG.md](CHANGELOG.md) para ver el historial de cambios.

## Licencia

[MIT](LICENSE)
