use chrono::Local;
use serde::Serialize;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};

use crate::emotes::is_allowed_emote_url;
use crate::types::{AppSettings, ChatMessage, MessageToken, Platform};

const MAX_REQUEST_BYTES: usize = 4096;
const BROADCAST_CAPACITY: usize = 128;
const OVERLAY_HTML: &str = include_str!("index.html");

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{EmoteData, ObsOverlayTheme, Platform};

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
            obs_overlay_theme: ObsOverlayTheme::Minimal,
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

    #[test]
    fn embeds_non_empty_overlay_html() {
        assert!(OVERLAY_HTML.contains("EventSource(\"/events\")"));
    }
}
