# MultiChat Viewer (Rust)

[English](README.md) | **Español**

Visor nativo y ligero de chat en vivo multiplataforma (**Twitch**, **YouTube** y **Kick**) escrito en Rust con `eframe`/`egui` y una interfaz oscura estilo neón.

## Características

- **Multistream unificado:** Conecta simultáneamente a canales en vivo de Twitch, YouTube y Kick.
- **Emotes integrados:** Soporte para emotes nativos de Twitch/YouTube/Kick + 7TV, BTTV y FrankerFaceZ.
- **Interfaz neón:** Barra lateral con estado en vivo y estadísticas de sesión, tarjetas de mensajes por plataforma y filtros rápidos.
- **Utilidades de stream:**
  - *Always on top* y control de opacidad de ventana (Windows).
  - Lectura de chat por voz (TTS) opcional (completa o solo donaciones/subs).
  - Resaltado de palabras clave y filtro de comandos de bots (`!...`).

## Descarga (Windows)

Puedes descargar el ejecutable precompilado (`MultiChat-Viewer-windows-x64.exe`) junto con su suma de verificación `SHA256SUMS.txt` desde la pestaña **[Releases](https://github.com/ignx-stack/multichat-viewer/releases)**.

Para comprobar la integridad en PowerShell:
```powershell
Get-FileHash .\MultiChat-Viewer-windows-x64.exe -Algorithm SHA256
```

## Compilación manual

Requisitos: [Rust](https://rustup.rs/) (edición 2021).

```bash
cargo build --release
```

El ejecutable optimizado se genera en `target/release/multichat-viewer-rust.exe` (Windows) o `target/release/multichat-viewer-rust` (Linux/macOS).

## Publicar una nueva Release

Al crear y subir un tag con prefijo `v`, GitHub Actions compila automáticamente el `.exe`, genera `SHA256SUMS.txt` y publica la Release:

```bash
git tag v0.2.0
git push origin v0.2.0
```

## Seguridad

- Todas las conexiones de red usan TLS (`rustls` con `webpki-roots`) y timeouts explícitos.
- Las descargas de emotes validan esquema `https://`, lista blanca de CDNs oficiales, tamaño máximo (2 MiB) y dimensiones máximas de decodificación (`512x512`).
- La configuración local se guarda en el directorio de configuración del usuario (`dirs::config_dir()`), nunca dentro del repositorio.

## Licencia

Distribuido bajo licencia [MIT](LICENSE).
