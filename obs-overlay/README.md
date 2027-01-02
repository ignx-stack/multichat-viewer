# MultiChat OBS Browser Source Overlay

English | [Castellano](README.es.md) | [← Main Project](../README.md)

Self-contained local **OBS Studio Browser Source** overlay built directly into MultiChat Viewer. It streams unified live chat from **Twitch**, **YouTube Live**, and **Kick** (including platform badges, `[HOST]`/`[MOD]` tags, colors, animated emotes, and Super Chats/Subs) with a transparent background—no external cloud services or accounts required.

## Files in this Folder

| File | Role |
| :--- | :--- |
| `server.rs` | Localhost-only (`127.0.0.1`) HTTP & Server-Sent Events (`/events`) Rust server compiled into MultiChat Viewer. |
| `index.html` | Transparent HTML/CSS/JS overlay rendered inside OBS Studio's Browser Source (embedded into the binary via `include_str!`). |

## How to Install in OBS Studio

### 1. Enable the overlay server in MultiChat Viewer
1. Open **MultiChat Viewer** and press `Ctrl+,` (or click **Settings** in the sidebar).
2. Scroll down to **OBS Browser Source overlay (local)** and check the box.
3. Choose your preferred options:
   - **Port** (default `8787`)
   - **Overlay style**: `Neon` (dark glass cards), `Minimal` (borderless shadow text), `Compact` (tight rows), `Frutiger Aero` (glossy aqua glass cards), `Aqua Night` (dark glossy aqua), or `Frosted Aurora` (dark aurora glassmorphism)
   - **Font size**: `12px`–`32px`
   - **Auto-fade**: hide old messages automatically after `N` seconds (`0` = keep visible)
   - **Show badges** / **Show timestamps** / **Align top** / **Donations only** / **Platform filter**
4. Click **Copy URL**.

### 2. Add a Browser Source in OBS Studio
1. In OBS Studio, go to your scene's **Sources** dock and click **`+`** → **Browser**.
2. Name it (e.g. `MultiChat Overlay`) and click **OK**.
3. Paste the copied URL into the **URL** field, for example:
   ```text
   http://127.0.0.1:8787/?theme=neon&font=16&fade=15&badges=1&ts=0
   ```
4. Recommended dimensions:
   - **Width:** `420` (or `480`)
   - **Height:** `680`
   - **Custom CSS:** leave empty (the overlay is already transparent), or add overrides below.
   - Optionally check **Shutdown source when not visible** and **Refresh browser when scene becomes active**.
5. Click **OK** and position the overlay box wherever you want on your canvas.

### 3. Test it Immediately (Without Going Live)
1. Back in MultiChat Viewer's **Settings** window, click **Test**.
2. A sample `[MOD]` alert message will appear inside your OBS scene immediately so you can verify placement, font size, and fade timing.

## URL Query Parameters

You can customize the URL directly in OBS Studio without changing app defaults:

| Parameter | Values | Default | Description |
| :--- | :--- | :---: | :--- |
| `theme` | `neon`, `minimal`, `compact`, `frutiger_aero`, `aqua_night`, `frosted_aurora` | `neon` | Visual layout of chat rows |
| `font` | `12`–`32` | `16` | Font size in pixels |
| `fade` | `0`–`300` | `0` | Seconds before messages fade out (`0` = disabled) |
| `badges` | `1` or `0` | `1` | Show or hide platform badges (`TW`, `YT`, `K`) |
| `ts` | `1` or `0` | `0` | Show or hide `HH:MM` timestamps |
| `align` | `bottom` or `top` | `bottom` | Anchor the chat feed to the bottom or top edge |
| `donations` | `1` or `0` | `0` | Show only donations, Bits, Super Chats, and subscriptions |
| `platform` | `twitch`, `youtube`, `kick`, `tiktok` | *(all)* | Show messages from a single platform |

## Optional Custom CSS in OBS Studio

If you want to tweak fonts or spacing directly inside OBS's **Custom CSS** box:

```css
/* Example: use a custom installed font and slightly rounder cards */
body { font-family: "Inter", "Segoe UI", sans-serif !important; }
.row { border-radius: 14px !important; }
```

## Security & Troubleshooting

- **Localhost only:** The server binds exclusively to `127.0.0.1` and is never exposed to your LAN or the internet.
- **No XSS:** All chat text is inserted via `textContent` (never `innerHTML`), emote URLs are checked against the official HTTPS CDN allowlist, and a strict `Content-Security-Policy` header is enforced.
- **Port already in use?** Change the port number in Settings (e.g. `8788`) and copy the updated URL into OBS.
- **Nothing shows up in OBS?** Make sure MultiChat Viewer is running with the OBS overlay checkbox enabled, then right-click the Browser Source in OBS → **Refresh**.
