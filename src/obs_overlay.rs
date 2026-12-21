use serde::Serialize;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};

use crate::emotes::is_allowed_emote_url;
use crate::types::{AppSettings, ChatMessage, MessageToken, Platform};
use chrono::Local;

const MAX_REQUEST_BYTES: usize = 4096;
const BROADCAST_CAPACITY: usize = 128;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum OverlayToken {
    Text { text: String },
    Emote { name: String, url: String },
}

#[derive(Debug, Clone, Serialize)]
struct OverlayPayload {
    platform: &'static str,
    platform_label: &'static str,
    author_name: String,
    author_color: String,
    is_owner: bool,
    is_moderator: bool,
    is_donation: bool,
    donation_text: Option<String>,
    timestamp: String,
    tokens: Vec<OverlayToken>,
    raw_text: String,
}

pub struct ObsOverlayHandle {
    tx: broadcast::Sender<String>,
    shutdown_tx: watch::Sender<bool>,
    port: u16,
}

impl ObsOverlayHandle {
    pub fn start(port: u16) -> Result<Self, String> {
        let std_listener = std::net::TcpListener::bind(("127.0.0.1", port))
            .map_err(|e| format!("127.0.0.1:{port}: {e}"))?;
        std_listener
            .set_nonblocking(true)
            .map_err(|e| e.to_string())?;
        let listener = TcpListener::from_std(std_listener).map_err(|e| e.to_string())?;

        let (tx, _) = broadcast::channel::<String>(BROADCAST_CAPACITY);
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let tx_clone = tx.clone();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        if let Ok((stream, _)) = accepted {
                            let rx = tx_clone.subscribe();
                            let stop = shutdown_rx.clone();
                            tokio::spawn(async move {
                                handle_connection(stream, rx, stop).await;
                            });
                        }
                    }
                }
            }
        });

        Ok(Self {
            tx,
            shutdown_tx,
            port,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn url_with_settings(&self, settings: &AppSettings) -> String {
        build_overlay_url(self.port, settings)
    }

    pub fn broadcast(&self, msg: &ChatMessage) {
        if let Some(json) = serialize_overlay_message(msg) {
            let _ = self.tx.send(json);
        }
    }

    pub fn send_test_message(&self) {
        let sample = ChatMessage {
            platform: Platform::Twitch,
            author_name: "MultiChat_Preview".into(),
            author_color: "#A78BFA".into(),
            is_owner: false,
            is_moderator: true,
            tokens: vec![MessageToken::Text(
                "OBS Browser Source overlay connected and ready!".into(),
            )],
            raw_text: "OBS Browser Source overlay connected and ready!".into(),
            timestamp: Local::now(),
            is_donation: true,
            donation_text: Some("Test Alert".into()),
            reply_to: None,
        };
        self.broadcast(&sample);
    }

    pub fn stop(self) {
        let _ = self.shutdown_tx.send(true);
    }
}

pub fn build_overlay_url(port: u16, settings: &AppSettings) -> String {
    let font = settings.obs_overlay_font_size.clamp(12, 32);
    let fade = settings.obs_overlay_fade_secs.min(300);
    let badges = if settings.obs_overlay_show_badges {
        1
    } else {
        0
    };
    let ts = if settings.obs_overlay_show_timestamps {
        1
    } else {
        0
    };
    format!(
        "http://127.0.0.1:{port}/?theme={}&font={font}&fade={fade}&badges={badges}&ts={ts}",
        settings.obs_overlay_theme.as_str()
    )
}

fn serialize_overlay_message(msg: &ChatMessage) -> Option<String> {
    let tokens = msg
        .tokens
        .iter()
        .map(|tok| match tok {
            MessageToken::Text(t) => OverlayToken::Text { text: t.clone() },
            MessageToken::Emote(e) if is_allowed_emote_url(&e.url) => OverlayToken::Emote {
                name: e.name.clone(),
                url: e.url.clone(),
            },
            MessageToken::Emote(e) => OverlayToken::Text {
                text: e.name.clone(),
            },
        })
        .collect();

    let payload = OverlayPayload {
        platform: msg.platform.as_str(),
        platform_label: msg.platform.short_label(),
        author_name: msg.author_name.clone(),
        author_color: msg.author_color.clone(),
        is_owner: msg.is_owner,
        is_moderator: msg.is_moderator,
        is_donation: msg.is_donation,
        donation_text: msg.donation_text.clone(),
        timestamp: msg.timestamp.format("%H:%M").to_string(),
        tokens,
        raw_text: msg.raw_text.clone(),
    };

    serde_json::to_string(&payload).ok()
}

fn parse_request_path(raw: &str) -> Option<&str> {
    let first_line = raw.lines().next()?;
    let mut parts = first_line.split_whitespace();
    let method = parts.next()?;
    let path = parts.next()?;
    if method != "GET" {
        return None;
    }
    Some(path.split('?').next().unwrap_or(path))
}

async fn handle_connection(
    mut stream: TcpStream,
    mut rx: broadcast::Receiver<String>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let mut buf = [0u8; MAX_REQUEST_BYTES];
    let n = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await {
        Ok(Ok(n)) if n > 0 => n,
        _ => return,
    };

    let req = String::from_utf8_lossy(&buf[..n]);
    match parse_request_path(&req) {
        Some("/") | Some("/index.html") => {
            let body = OVERLAY_HTML.as_bytes();
            let header = format!(
                "HTTP/1.1 200 OK\r\n\
                 Content-Type: text/html; charset=utf-8\r\n\
                 Content-Length: {}\r\n\
                 Cache-Control: no-store\r\n\
                 Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src https:; connect-src 'self'\r\n\
                 Connection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes()).await;
            let _ = stream.write_all(body).await;
            let _ = stream.flush().await;
        }
        Some("/events") => {
            let header = "HTTP/1.1 200 OK\r\n\
                          Content-Type: text/event-stream\r\n\
                          Cache-Control: no-cache\r\n\
                          Connection: keep-alive\r\n\r\n\
                          : connected\n\n";
            if stream.write_all(header.as_bytes()).await.is_err() {
                return;
            }
            let _ = stream.flush().await;

            let mut keepalive = tokio::time::interval(Duration::from_secs(15));
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    _ = keepalive.tick() => {
                        if stream.write_all(b": ping\n\n").await.is_err() {
                            break;
                        }
                    }
                    msg = rx.recv() => {
                        match msg {
                            Ok(json) => {
                                let frame = format!("data: {json}\n\n");
                                if stream.write_all(frame.as_bytes()).await.is_err() {
                                    break;
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            }
        }
        _ => {
            let resp =
                "HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found";
            let _ = stream.write_all(resp.as_bytes()).await;
        }
    }
}

const OVERLAY_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>MultiChat OBS Overlay</title>
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: 100%;
    height: 100%;
    background: transparent;
    overflow: hidden;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    color: #f5f3ff;
  }
  #feed {
    position: absolute;
    left: 10px;
    right: 10px;
    bottom: 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .row {
    background: rgba(21, 18, 38, 0.84);
    border: 1px solid rgba(124, 58, 237, 0.35);
    border-radius: 10px;
    padding: 7px 11px;
    line-height: 1.38;
    font-size: var(--chat-font-size, 16px);
    word-wrap: break-word;
    animation: fadeIn 0.18s ease-out;
    transition: opacity 0.4s ease;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.85);
  }
  body.theme-minimal .row {
    background: transparent;
    border: none;
    border-radius: 0;
    padding: 2px 4px;
    text-shadow: 0 2px 4px rgba(0, 0, 0, 0.95), 0 0 8px rgba(0, 0, 0, 0.85);
  }
  body.theme-compact #feed { gap: 3px; }
  body.theme-compact .row {
    padding: 4px 8px;
    border-radius: 6px;
    line-height: 1.25;
  }
  .row.fading { opacity: 0; }
  .row.donation {
    background: rgba(202, 138, 4, 0.32);
    border-color: rgba(251, 191, 36, 0.85);
  }
  body.theme-minimal .row.donation {
    background: rgba(202, 138, 4, 0.25);
    border-left: 3px solid #fbbf24;
    padding-left: 8px;
  }
  .ts {
    color: rgba(245, 243, 255, 0.65);
    font-size: 0.78em;
    margin-right: 6px;
  }
  .badge {
    display: inline-block;
    font-size: 11px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 5px;
    margin-right: 6px;
    vertical-align: middle;
  }
  .badge.twitch { background: #9146ff; color: #fff; }
  .badge.youtube { background: #ff0000; color: #fff; }
  .badge.kick { background: #53fc18; color: #000; }
  .role {
    font-size: 11px;
    font-weight: 700;
    margin-right: 5px;
  }
  .role.host { color: #fbbf24; }
  .role.mod { color: #22c55e; }
  .author { font-weight: 700; margin-right: 6px; }
  .donation-note { color: #fbbf24; font-style: italic; margin-right: 6px; }
  .emote {
    height: 1.45em;
    width: auto;
    vertical-align: middle;
    margin: 0 2px;
  }
  @keyframes fadeIn {
    from { opacity: 0; transform: translateY(8px); }
    to { opacity: 1; transform: translateY(0); }
  }
</style>
</head>
<body>
<div id="feed"></div>
<script>
  const params = new URLSearchParams(window.location.search);
  const theme = params.get("theme") || "neon";
  const fontPx = Math.min(32, Math.max(12, parseInt(params.get("font") || "16", 10) || 16));
  const fadeSecs = Math.min(300, Math.max(0, parseInt(params.get("fade") || "0", 10) || 0));
  const showBadges = params.get("badges") !== "0";
  const showTs = params.get("ts") === "1";

  document.documentElement.style.setProperty("--chat-font-size", fontPx + "px");
  if (theme === "minimal" || theme === "compact") {
    document.body.classList.add("theme-" + theme);
  }

  const feed = document.getElementById("feed");
  const MAX_ROWS = 35;

  function appendMessage(msg) {
    const row = document.createElement("div");
    row.className = msg.is_donation ? "row donation" : "row";

    if (showBadges) {
      const badge = document.createElement("span");
      badge.className = "badge " + msg.platform;
      badge.textContent = msg.platform_label;
      row.appendChild(badge);
    }

    if (showTs && msg.timestamp) {
      const ts = document.createElement("span");
      ts.className = "ts";
      ts.textContent = msg.timestamp;
      row.appendChild(ts);
    }

    if (msg.is_owner) {
      const role = document.createElement("span");
      role.className = "role host";
      role.textContent = "[HOST]";
      row.appendChild(role);
    } else if (msg.is_moderator) {
      const role = document.createElement("span");
      role.className = "role mod";
      role.textContent = "[MOD]";
      row.appendChild(role);
    }

    const author = document.createElement("span");
    author.className = "author";
    author.style.color = msg.author_color || "#60a5fa";
    author.textContent = msg.author_name;
    row.appendChild(author);

    if (msg.donation_text) {
      const note = document.createElement("span");
      note.className = "donation-note";
      note.textContent = "(" + msg.donation_text + ")";
      row.appendChild(note);
    }

    if (Array.isArray(msg.tokens) && msg.tokens.length > 0) {
      for (const tok of msg.tokens) {
        if (tok.kind === "emote" && tok.url) {
          const img = document.createElement("img");
          img.className = "emote";
          img.src = tok.url;
          img.alt = tok.name || "";
          row.appendChild(img);
        } else if (tok.text) {
          row.appendChild(document.createTextNode(tok.text + " "));
        }
      }
    } else if (msg.raw_text) {
      row.appendChild(document.createTextNode(msg.raw_text));
    }

    feed.appendChild(row);
    while (feed.children.length > MAX_ROWS) {
      feed.removeChild(feed.firstChild);
    }
    if (fadeSecs > 0) {
      setTimeout(() => {
        row.classList.add("fading");
        setTimeout(() => {
          if (row.parentNode === feed) feed.removeChild(row);
        }, 450);
      }, fadeSecs * 1000);
    }
  }

  function connect() {
    const es = new EventSource("/events");
    es.onmessage = (ev) => {
      try {
        appendMessage(JSON.parse(ev.data));
      } catch (_) {}
    };
    es.onerror = () => {
      es.close();
      setTimeout(connect, 2000);
    };
  }

  connect();
</script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{EmoteData, Platform};
    use chrono::Local;

    #[test]
    fn parses_http_get_paths_and_rejects_other_methods() {
        assert_eq!(
            parse_request_path("GET / HTTP/1.1\r\nHost: localhost"),
            Some("/")
        );
        assert_eq!(
            parse_request_path("GET /events?v=1 HTTP/1.1\r\nHost: localhost"),
            Some("/events")
        );
        assert_eq!(parse_request_path("POST /events HTTP/1.1\r\n"), None);
    }

    #[test]
    fn serializes_overlay_message_and_filters_disallowed_emote_urls() {
        let msg = ChatMessage {
            platform: Platform::Twitch,
            author_name: "Alice".into(),
            author_color: "#9146FF".into(),
            is_owner: false,
            is_moderator: true,
            tokens: vec![
                MessageToken::Emote(EmoteData {
                    name: "Kappa".into(),
                    url: "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0".into(),
                }),
                MessageToken::Emote(EmoteData {
                    name: "BadEmote".into(),
                    url: "http://evil.example/x.png".into(),
                }),
            ],
            raw_text: "Kappa BadEmote".into(),
            timestamp: Local::now(),
            is_donation: true,
            donation_text: Some("500 bits".into()),
            reply_to: None,
        };

        let json_str = serialize_overlay_message(&msg).expect("serialized");
        let parsed: serde_json::Value = serde_json::from_str(&json_str).expect("valid json");
        assert_eq!(parsed["platform"], "twitch");
        assert_eq!(parsed["is_donation"], true);
        assert_eq!(parsed["tokens"][0]["kind"], "emote");
        assert_eq!(parsed["tokens"][1]["kind"], "text");
        assert_eq!(parsed["tokens"][1]["text"], "BadEmote");
    }

    #[test]
    fn builds_obs_overlay_url_with_clamped_query_params() {
        let settings = AppSettings {
            obs_overlay_theme: crate::types::ObsOverlayTheme::Minimal,
            obs_overlay_font_size: 20,
            obs_overlay_fade_secs: 15,
            obs_overlay_show_badges: false,
            obs_overlay_show_timestamps: true,
            ..Default::default()
        };

        let url = build_overlay_url(8787, &settings);
        assert_eq!(
            url,
            "http://127.0.0.1:8787/?theme=minimal&font=20&fade=15&badges=0&ts=1"
        );
    }
}
