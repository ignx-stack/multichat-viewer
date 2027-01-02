# Overlay OBS Browser Source para MultiChat

[English](README.md) | Castellano | [← Proyecto Principal](../README.es.md)

Overlay local de **Browser Source para OBS Studio** integrado directamente en MultiChat Viewer. Muestra el chat unificado en directo de **Twitch**, **YouTube Live** y **Kick** (con insignias de plataforma, etiquetas `[HOST]`/`[MOD]`, colores, emotes animados y Super Chats/Subs) sobre fondo transparente, sin depender de servidores externos ni cuentas de terceros.

## Archivos en esta carpeta

| Archivo | Función |
| :--- | :--- |
| `server.rs` | Servidor local en Rust (`127.0.0.1`) HTTP + Server-Sent Events (`/events`) compilado dentro de MultiChat Viewer. |
| `index.html` | Plantilla HTML/CSS/JS transparente renderizada por el Browser Source de OBS (incrustada en el binario con `include_str!`). |

## Cómo instalarlo en OBS Studio

### 1. Activar el servidor del overlay en MultiChat Viewer
1. Abre **MultiChat Viewer** y pulsa `Ctrl+,` (o haz clic en **Configuración** en la barra lateral).
2. Baja hasta **Overlay OBS Browser Source (local)** y marca la casilla.
3. Ajusta el estilo a tu gusto:
   - **Puerto** (por defecto `8787`)
   - **Estilo overlay**: `Neon` (tarjetas oscuras translúcidas), `Minimal` (solo texto con sombra nítida), `Compact` (filas compactas), `Frutiger Aero` (cristal aqua brillante), `Aqua Night` (aqua glossy oscuro) o `Frosted Aurora` (glassmorphism oscuro)
   - **Tamaño de fuente**: `12px`–`32px`
   - **Desvanecer**: oculta mensajes antiguos automáticamente tras `N` segundos (`0` = permanentes)
   - **Mostrar badges** / **Mostrar hora** / **Alinear arriba** / **Solo donaciones** / **Filtro plataforma**
4. Haz clic en **Copiar URL**.

### 2. Añadir el Browser Source en OBS Studio
1. En OBS Studio, dentro del panel **Fuentes** de tu escena, pulsa **`+`** → **Navegador** (*Browser*).
2. Ponle nombre (por ejemplo `MultiChat Overlay`) y pulsa **Aceptar**.
3. Pega la URL copiada en el campo **URL**, por ejemplo:
   ```text
   http://127.0.0.1:8787/?theme=neon&font=16&fade=15&badges=1&ts=0
   ```
4. Medidas recomendadas:
   - **Ancho:** `420` (o `480`)
   - **Alto:** `680`
   - **CSS personalizado:** déjalo vacío (el fondo ya es transparente), o usa los ejemplos de abajo.
   - Opcionalmente activa **Apagar fuente cuando no sea visible** y **Actualizar el navegador cuando la escena se active**.
5. Pulsa **Aceptar** y coloca el recuadro donde quieras en tu escena.

### 3. Probarlo al instante (sin estar en directo)
1. Vuelve a la ventana de **Configuración** de MultiChat Viewer y pulsa **Probar**.
2. Aparecerá al instante un mensaje de prueba `[MOD]` dentro de tu escena de OBS para comprobar posición, tamaño de letra y desvanecimiento.

## Parámetros de la URL

También puedes editar los parámetros directamente en OBS sin cambiar los ajustes de la app:

| Parámetro | Valores | Por defecto | Descripción |
| :--- | :--- | :---: | :--- |
| `theme` | `neon`, `minimal`, `compact`, `frutiger_aero`, `aqua_night`, `frosted_aurora` | `neon` | Estilo visual de los mensajes |
| `font` | `12`–`32` | `16` | Tamaño de fuente en píxeles |
| `fade` | `0`–`300` | `0` | Segundos antes de ocultar cada mensaje (`0` = desactivado) |
| `badges` | `1` o `0` | `1` | Mostrar u ocultar badges de plataforma (`TW`, `YT`, `K`) |
| `ts` | `1` o `0` | `0` | Mostrar u ocultar la hora (`HH:MM`) |
| `align` | `bottom` o `top` | `bottom` | Anclar el chat al borde inferior o superior |
| `donations` | `1` o `0` | `0` | Mostrar solo donaciones, Bits, Super Chats y suscripciones |
| `platform` | `twitch`, `youtube`, `kick`, `tiktok` | *(todas)* | Filtrar mensajes de una sola plataforma |

## CSS personalizado opcional en OBS Studio

Si quieres personalizar aún más la tipografía o bordes desde la caja **CSS personalizado** de OBS:

```css
/* Ejemplo: usar otra fuente instalada y bordes más redondeados */
body { font-family: "Inter", "Segoe UI", sans-serif !important; }
.row { border-radius: 14px !important; }
```

## Seguridad y solución de problemas

- **Solo local:** El servidor escucha únicamente en `127.0.0.1` y nunca se expone a tu red local ni a internet.
- **Sin XSS:** Todo el texto se inserta con `textContent` (nunca `innerHTML`), las URLs de emotes pasan por la lista blanca oficial HTTPS y se envía cabecera `Content-Security-Policy` estricta.
- **¿Puerto ocupado?** Cambia el puerto en Configuración (ej. `8788`) y vuelve a copiar la URL en OBS.
- **¿No aparece nada en OBS?** Comprueba que MultiChat Viewer esté abierto con la casilla del overlay activada, luego clic derecho en la fuente de Navegador en OBS → **Actualizar**.
