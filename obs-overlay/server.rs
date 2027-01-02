use jiff::ZonedDateTime;
use serde::Serialize;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch, Semaphore};

use crate::emotes::{is_allowed_emote_url, ALLOWED_EMOTE_HOSTS};
use crate::types::{AppSettings, ChatMessage, MessageToken, Platform};
use crate::utils::normalize_hex_color;

const MAX_REQUEST_BYTES: usize = 4096;
const BROADCAST_CAPACITY: usize = 128;
const MAX_OVERLAY_CONNECTIONS: usize = 32;
const OVERLAY_HTML: &str = include_str!("index.html");
const OVERLAY_ICON: &[u8] = include_bytes!("../assets/icon.png");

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
        let conn_limit = Arc::new(Semaphore::new(MAX_OVERLAY_CONNECTIONS));

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        if let Ok((mut stream, _)) = accepted {
                            match conn_limit.clone().try_acquire_owned() {
                                Ok(permit) => {
                                    let rx = tx_clone.subscribe();
                                    let stop = shutdown_rx.clone();
                                    tokio::spawn(async move {
                                        let _permit = permit;
                                        handle_connection(stream, port, rx, stop).await;
                                    });
                                }
                                Err(_) => {
                                    tokio::spawn(async move {
                                        let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 4\r\nConnection: close\r\n\r\nBusy";
                                        let _ = stream.write_all(resp.as_bytes()).await;
                                    });
                                }
                            }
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
            timestamp: ZonedDateTime::now(),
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
    let mut url = format!(
        "http://127.0.0.1:{port}/?theme={}&font={font}&fade={fade}&badges={badges}&ts={ts}",
        settings.obs_overlay_theme.as_str()
    );
    if settings.obs_overlay_align_top {
        url.push_str("&align=top");
    }
    if settings.obs_overlay_donations_only {
        url.push_str("&donations=1");
    }
    if let Some(platform) = settings.obs_overlay_platform {
        url.push_str("&platform=");
        url.push_str(platform.as_str());
    }
    url
}

fn overlay_csp_header() -> &'static str {
    static CSP: OnceLock<String> = OnceLock::new();
    CSP.get_or_init(|| {
        let mut img_sources = Vec::with_capacity(ALLOWED_EMOTE_HOSTS.len() * 2 + 1);
        img_sources.push("'self'".to_string());
        for host in ALLOWED_EMOTE_HOSTS {
            img_sources.push(format!("https://{host}"));
            img_sources.push(format!("https://*.{host}"));
        }
        format!(
            "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src {}; connect-src 'self'",
            img_sources.join(" ")
        )
    })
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

    let safe_color =
        normalize_hex_color(&msg.author_color).unwrap_or_else(|| "#60A5FA".to_string());

    let payload = OverlayPayload {
        platform: msg.platform.as_str(),
        platform_label: msg.platform.short_label(),
        author_name: msg.author_name.clone(),
        author_color: safe_color,
        is_owner: msg.is_owner,
        is_moderator: msg.is_moderator,
        is_donation: msg.is_donation,
        donation_text: msg.donation_text.clone(),
        timestamp: msg.timestamp.strftime("%H:%M").to_string(),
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

fn is_allowed_local_host(host: &str, port: u16) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    lower == format!("127.0.0.1:{port}")
        || lower == format!("localhost:{port}")
        || lower == format!("[::1]:{port}")
}

fn is_allowed_local_origin(origin: &str, port: u16) -> bool {
    let lower = origin.trim().to_ascii_lowercase();
    lower == format!("http://127.0.0.1:{port}")
        || lower == format!("http://localhost:{port}")
        || lower == format!("http://[::1]:{port}")
}

fn validate_local_request_headers(raw: &str, port: u16) -> bool {
    let mut saw_host = false;
    for line in raw.lines().skip(1) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            let name_lower = name.trim().to_ascii_lowercase();
            if name_lower == "host" {
                if saw_host || !is_allowed_local_host(value, port) {
                    return false;
                }
                saw_host = true;
            } else if name_lower == "origin" && !is_allowed_local_origin(value, port) {
                return false;
            }
        }
    }
    saw_host
}

async fn read_http_request(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(512);
    let mut tmp = [0u8; 1024];
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);

    while buf.len() < MAX_REQUEST_BYTES {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return None;
        }
        let n = match tokio::time::timeout(remaining, stream.read(&mut tmp)).await {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => n,
            _ => return None,
        };
        let to_take = n.min(MAX_REQUEST_BYTES - buf.len());
        buf.extend_from_slice(&tmp[..to_take]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }

    if buf.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

async fn handle_connection(
    mut stream: TcpStream,
    port: u16,
    mut rx: broadcast::Receiver<String>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let Some(req) = read_http_request(&mut stream).await else {
        return;
    };

    if !validate_local_request_headers(&req, port) {
        let resp =
            "HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden";
        let _ = stream.write_all(resp.as_bytes()).await;
        return;
    }

    match parse_request_path(&req) {
        Some("/") | Some("/index.html") => {
            let body = OVERLAY_HTML.as_bytes();
            let csp = overlay_csp_header();
            let header = format!(
                "HTTP/1.1 200 OK\r\n\
                 Content-Type: text/html; charset=utf-8\r\n\
                 Content-Length: {}\r\n\
                 Cache-Control: no-store\r\n\
                 X-Content-Type-Options: nosniff\r\n\
                 Referrer-Policy: no-referrer\r\n\
                 Content-Security-Policy: {csp}\r\n\
                 Connection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes()).await;
            let _ = stream.write_all(body).await;
            let _ = stream.flush().await;
        }
        Some("/icon.png") => {
            let header = format!(
                "HTTP/1.1 200 OK\r\n\
                 Content-Type: image/png\r\n\
                 Content-Length: {}\r\n\
                 Cache-Control: public, max-age=86400\r\n\
                 X-Content-Type-Options: nosniff\r\n\
                 Connection: close\r\n\r\n",
                OVERLAY_ICON.len()
            );
            let _ = stream.write_all(header.as_bytes()).await;
            let _ = stream.write_all(OVERLAY_ICON).await;
            let _ = stream.flush().await;
        }
        Some("/events") => {
            let header = "HTTP/1.1 200 OK\r\n\
                          Content-Type: text/event-stream\r\n\
                          Cache-Control: no-cache\r\n\
                          X-Content-Type-Options: nosniff\r\n\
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
            parse_request_path("GET / HTTP/1.1\r\nHost: 127.0.0.1:8787"),
            Some("/")
        );
        assert_eq!(
            parse_request_path("GET /events?v=1 HTTP/1.1\r\nHost: localhost:8787"),
            Some("/events")
        );
        assert_eq!(parse_request_path("POST /events HTTP/1.1\r\n"), None);
    }

    #[test]
    fn validates_local_host_and_origin_headers_against_dns_rebinding() {
        assert!(validate_local_request_headers(
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:8787\r\n\r\n",
            8787
        ));
        assert!(validate_local_request_headers(
            "GET /events HTTP/1.1\r\nHost: localhost:8787\r\nOrigin: http://localhost:8787\r\n\r\n",
            8787
        ));
        assert!(!validate_local_request_headers(
            "GET /events HTTP/1.1\r\nHost: evil.example:8787\r\n\r\n",
            8787
        ));
        assert!(!validate_local_request_headers(
            "GET /events HTTP/1.1\r\nHost: 127.0.0.1:8787\r\nOrigin: https://evil.example\r\n\r\n",
            8787
        ));
        assert!(!validate_local_request_headers(
            "GET / HTTP/1.1\r\n\r\n",
            8787
        ));
    }

    #[test]
    fn serializes_overlay_message_and_filters_disallowed_emote_urls() {
        let msg = ChatMessage {
            platform: Platform::Twitch,
            author_name: "Alice".into(),
            author_color: "transparent".into(),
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
            timestamp: ZonedDateTime::now(),
            is_donation: true,
            donation_text: Some("500 bits".into()),
            reply_to: None,
        };

        let json_str = serialize_overlay_message(&msg).expect("serialized");
        let parsed: serde_json::Value = serde_json::from_str(&json_str).expect("valid json");
        assert_eq!(parsed["platform"], "twitch");
        assert_eq!(parsed["author_color"], "#60A5FA");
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

        let aero = AppSettings {
            obs_overlay_theme: ObsOverlayTheme::FrutigerAero,
            ..Default::default()
        };
        assert!(build_overlay_url(8787, &aero).contains("theme=frutiger_aero"));

        let filtered = AppSettings {
            obs_overlay_theme: ObsOverlayTheme::AquaNight,
            obs_overlay_align_top: true,
            obs_overlay_donations_only: true,
            obs_overlay_platform: Some(Platform::YouTube),
            ..Default::default()
        };
        let filtered_url = build_overlay_url(8787, &filtered);
        assert!(filtered_url.contains("theme=aqua_night"));
        assert!(filtered_url.contains("&align=top"));
        assert!(filtered_url.contains("&donations=1"));
        assert!(filtered_url.contains("&platform=youtube"));
    }

    #[test]
    fn embeds_non_empty_overlay_html_and_strict_csp() {
        assert!(OVERLAY_HTML.contains("EventSource(\"/events\")"));
        assert!(OVERLAY_HTML.contains("theme-frutiger_aero"));
        assert!(OVERLAY_HTML.contains("theme-aqua_night"));
        assert!(OVERLAY_HTML.contains("theme-frosted_aurora"));
        assert!(OVERLAY_HTML.contains("align-top"));
        assert!(!OVERLAY_HTML.contains("innerHTML"));
        assert!(OVERLAY_HTML.contains("property=\"og:title\""));
        assert!(OVERLAY_HTML.contains("property=\"og:image\""));
        assert!(OVERLAY_HTML.contains("slashed-zero"));
        assert!(OVERLAY_HTML.contains("isolation: isolate"));
        assert!(OVERLAY_HTML.contains("prefers-reduced-motion: reduce"));
        assert!(OVERLAY_HTML.contains("hanging-punctuation"));
        assert!(OVERLAY_HTML.contains(":focus-visible"));
        assert!(OVERLAY_HTML.contains("min-width: 1.45em"));
        assert!(OVERLAY_ICON.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(overlay_csp_header().contains("img-src 'self'"));
        assert!(overlay_csp_header().contains("https://cdn.7tv.app"));
        assert!(!overlay_csp_header().contains("img-src https:;"));
    }
}
