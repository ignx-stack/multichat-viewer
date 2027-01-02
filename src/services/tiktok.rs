use jiff::ZonedDateTime;
use piratetok_live_rs::errors::TikTokLiveError;
use piratetok_live_rs::http::api::fetch_room_id;
use piratetok_live_rs::http::sigi::scrape_profile;
use piratetok_live_rs::http::ttwid::fetch_ttwid;
use piratetok_live_rs::http::ua::system_timezone;
use piratetok_live_rs::structs::config::TikTokLiveConfig;
use piratetok_live_rs::structs::proto::messages::{WebcastChatMessage, WebcastGiftMessage};
use piratetok_live_rs::structs::TikTokLiveEvent;
use piratetok_live_rs::websocket::connection::{run_websocket, WsSession};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

use crate::emotes::{tokenize_text_with_emotes, EmoteStore};
use crate::services::{next_backoff, send_chat_message, sleep_or_cancel, INITIAL_RECONNECT_DELAY};
use crate::types::{AppEvent, ChatMessage, EmoteData, Platform, StreamStatus};
use crate::utils::hash_color;

fn build_tiktok_ws_url(room_id: &str, tz: &str, config: &TikTokLiveConfig) -> String {
    let browser_lang = config.browser_language();
    let heartbeat_ms = config.heartbeat_interval.as_millis().to_string();
    let params: &[(&str, &str)] = &[
        ("version_code", "180800"),
        ("device_platform", "web"),
        ("cookie_enabled", "true"),
        ("screen_width", "1920"),
        ("screen_height", "1080"),
        ("browser_language", &browser_lang),
        ("browser_platform", "Win32"),
        ("browser_name", "Mozilla"),
        ("browser_version", "5.0 (Windows)"),
        ("browser_online", "true"),
        ("tz_name", tz),
        ("app_name", "tiktok_web"),
        ("sup_ws_ds_opt", "1"),
        ("update_version_code", "2.0.0"),
        ("compress", if config.compress { "gzip" } else { "" }),
        ("webcast_language", &config.language),
        ("ws_direct", "1"),
        ("aid", "1988"),
        ("live_id", "12"),
        ("app_language", &config.language),
        ("client_enter", "1"),
        ("room_id", room_id),
        ("identity", "audience"),
        ("history_comment_count", "6"),
        ("last_rtt", "120.000"),
        ("heartbeat_duration", &heartbeat_ms),
        ("resp_content_type", "protobuf"),
        ("did_rule", "3"),
    ];

    let base = format!(
        "{}/webcast/im/ws_proxy/ws_reuse_supplement/",
        config.ws_base()
    );
    reqwest::Url::parse_with_params(&base, params)
        .map(|u| u.to_string())
        .unwrap_or(base)
}

async fn resolve_tiktok_session(
    channel: &str,
) -> Result<(TikTokLiveConfig, String, String, String), TikTokLiveError> {
    let mut config = TikTokLiveConfig::new(channel);
    config.timeout = Duration::from_secs(15);
    let user_agent = config.resolved_user_agent();
    let ttwid = fetch_ttwid(&config.ttwid_request(&user_agent)).await?;

    let room_id = match fetch_room_id(channel, config.fetch_params()).await {
        Ok(res) if !res.room_id.is_empty() => res.room_id,
        _ => {
            // Fallback: extract room_id directly from tiktok.com/@<user> SSR state when api-live returns 403.
            let profile = scrape_profile(channel, &ttwid, &config.fetch_params()).await?;
            if profile.room_id.is_empty() {
                return Err(TikTokLiveError::invalid(format!(
                    "@{channel} is not currently live"
                )));
            }
            profile.room_id
        }
    };

    Ok((config, room_id, ttwid, user_agent))
}

pub async fn run(
    channel: String,
    stream_id: String,
    tx: mpsc::Sender<AppEvent>,
    mut cancel_rx: watch::Receiver<bool>,
    ctx: egui::Context,
    emotes: EmoteStore,
) {
    let mut backoff = INITIAL_RECONNECT_DELAY;
    let channel_key = format!("tiktok:{channel}");

    loop {
        if *cancel_rx.borrow() {
            break;
        }

        let _ = tx.try_send(AppEvent::Status {
            stream_id: stream_id.clone(),
            status: StreamStatus::Connecting,
        });
        ctx.request_repaint();

        let resolved = tokio::select! {
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    break;
                }
                continue;
            }
            res = resolve_tiktok_session(&channel) => res,
        };

        let (config, room_id, ttwid, user_agent) = match resolved {
            Ok(tuple) => tuple,
            Err(e) => {
                let _ = tx.try_send(AppEvent::Status {
                    stream_id: stream_id.clone(),
                    status: StreamStatus::Error(format!(
                        "TikTok: {e} (reintentando en {}s)",
                        backoff.as_secs()
                    )),
                });
                ctx.request_repaint();
                if sleep_or_cancel(backoff, &mut cancel_rx).await {
                    break;
                }
                backoff = next_backoff(backoff);
                continue;
            }
        };

        let tz = system_timezone();
        let ws_url = build_tiktok_ws_url(&room_id, &tz, &config);
        let cookie = config.ws_cookie(&ttwid);
        let accept_language = config.accept_language();

        let (ev_tx, mut ev_rx) = mpsc::channel::<TikTokLiveEvent>(256);
        let ws_handle = tokio::spawn(async move {
            let ws_session = WsSession {
                url: &ws_url,
                cookies: &cookie,
                user_agent: &user_agent,
                room_id: &room_id,
                heartbeat_interval: config.heartbeat_interval,
                stale_timeout: config.stale_timeout,
                proxy: config.proxy.as_deref(),
                accept_language: &accept_language,
            };
            let _ = run_websocket(&ws_session, ev_tx).await;
        });

        backoff = INITIAL_RECONNECT_DELAY;
        let _ = tx.try_send(AppEvent::Status {
            stream_id: stream_id.clone(),
            status: StreamStatus::Connected,
        });
        ctx.request_repaint();

        let mut ended_cleanly = false;
        loop {
            let next_ev = tokio::select! {
                _ = cancel_rx.changed() => {
                    if *cancel_rx.borrow() {
                        ended_cleanly = true;
                        break;
                    }
                    continue;
                }
                ev = ev_rx.recv() => ev,
            };

            match next_ev {
                Some(TikTokLiveEvent::Chat(chat)) => {
                    let emote_map = emotes.get_emotes_for_channel(&channel_key).await;
                    if let Some(msg) = chat_event_to_message(&chat, &emote_map) {
                        send_chat_message(&tx, msg);
                        ctx.request_repaint();
                    }
                }
                Some(TikTokLiveEvent::Gift(gift)) => {
                    if let Some(msg) = gift_event_to_message(&gift) {
                        send_chat_message(&tx, msg);
                        ctx.request_repaint();
                    }
                }
                Some(TikTokLiveEvent::LiveEnded(_)) => {
                    let _ = tx.try_send(AppEvent::Status {
                        stream_id: stream_id.clone(),
                        status: StreamStatus::Error("TikTok live ended".into()),
                    });
                    ctx.request_repaint();
                    ended_cleanly = true;
                    break;
                }
                Some(TikTokLiveEvent::Disconnected) | None => {
                    break;
                }
                Some(_) => {}
            }
        }

        ws_handle.abort();

        if ended_cleanly || *cancel_rx.borrow() {
            break;
        }

        let _ = tx.try_send(AppEvent::Status {
            stream_id: stream_id.clone(),
            status: StreamStatus::Error(format!(
                "TikTok desconectado (reintentando en {}s)",
                backoff.as_secs()
            )),
        });
        ctx.request_repaint();
        if sleep_or_cancel(backoff, &mut cancel_rx).await {
            break;
        }
        backoff = next_backoff(backoff);
    }

    let _ = tx.try_send(AppEvent::Status {
        stream_id,
        status: StreamStatus::Disconnected,
    });
    ctx.request_repaint();
}

fn display_author_name(
    user: Option<&piratetok_live_rs::structs::proto::user::UserIdentity>,
) -> String {
    match user {
        Some(u) if !u.nickname.trim().is_empty() => u.nickname.trim().to_string(),
        Some(u) if !u.unique_id.trim().is_empty() => u.unique_id.trim().to_string(),
        _ => "TikTok User".to_string(),
    }
}

fn chat_event_to_message(
    chat: &WebcastChatMessage,
    emote_map: &HashMap<String, EmoteData>,
) -> Option<ChatMessage> {
    let raw_text = chat.comment.trim().to_string();
    if raw_text.is_empty() {
        return None;
    }
    let author_name = display_author_name(chat.user.as_ref());
    let (is_owner, is_moderator) = chat
        .user_identity
        .as_ref()
        .map(|id| (id.is_anchor, id.is_moderator_of_anchor))
        .unwrap_or((false, false));

    let tokens = tokenize_text_with_emotes(&raw_text, emote_map);
    Some(ChatMessage {
        platform: Platform::TikTok,
        author_name: author_name.clone(),
        author_color: hash_color(&author_name),
        is_owner,
        is_moderator,
        tokens,
        raw_text,
        timestamp: ZonedDateTime::now(),
        is_donation: false,
        donation_text: None,
        reply_to: None,
    })
}

fn gift_event_to_message(gift: &WebcastGiftMessage) -> Option<ChatMessage> {
    let is_combo = gift.gift_details.as_ref().map(|d| d.combo).unwrap_or(false);
    // Avoid spamming intermediate streak frames for combo gifts; emit once finished.
    if is_combo && gift.repeat_end == 0 {
        return None;
    }

    let author_name = display_author_name(gift.user.as_ref());
    let gift_name = gift
        .gift_details
        .as_ref()
        .map(|d| {
            if !d.gift_name.trim().is_empty() {
                d.gift_name.trim().to_string()
            } else if !d.describe.trim().is_empty() {
                d.describe.trim().to_string()
            } else {
                format!("Gift #{}", gift.gift_id)
            }
        })
        .unwrap_or_else(|| format!("Gift #{}", gift.gift_id));
    let count = gift.repeat_count.max(1);
    let label = if count > 1 {
        format!("{gift_name} ×{count}")
    } else {
        gift_name
    };

    Some(ChatMessage {
        platform: Platform::TikTok,
        author_name: author_name.clone(),
        author_color: hash_color(&author_name),
        is_owner: false,
        is_moderator: false,
        tokens: Vec::new(),
        raw_text: String::new(),
        timestamp: ZonedDateTime::now(),
        is_donation: true,
        donation_text: Some(label),
        reply_to: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use piratetok_live_rs::structs::proto::gift_types::GiftDetails;
    use piratetok_live_rs::structs::proto::types::UserIdentityContext;
    use piratetok_live_rs::structs::proto::user::UserIdentity;

    #[test]
    fn converts_tiktok_chat_with_roles() {
        let chat = WebcastChatMessage {
            user: Some(UserIdentity {
                nickname: "AnaLive".into(),
                unique_id: "analive_tt".into(),
                ..Default::default()
            }),
            comment: "Hola desde TikTok!".into(),
            user_identity: Some(UserIdentityContext {
                is_moderator_of_anchor: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        let msg = chat_event_to_message(&chat, &HashMap::new()).expect("chat msg");
        assert_eq!(msg.platform, Platform::TikTok);
        assert_eq!(msg.author_name, "AnaLive");
        assert!(msg.is_moderator);
        assert!(!msg.is_owner);
        assert_eq!(msg.raw_text, "Hola desde TikTok!");
    }

    #[test]
    fn converts_tiktok_gift_and_skips_unfinished_combo() {
        let in_progress = WebcastGiftMessage {
            user: Some(UserIdentity {
                nickname: "Gifter".into(),
                ..Default::default()
            }),
            repeat_count: 3,
            repeat_end: 0,
            gift_details: Some(GiftDetails {
                gift_name: "Rose".into(),
                combo: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(gift_event_to_message(&in_progress).is_none());

        let finished = WebcastGiftMessage {
            repeat_end: 1,
            repeat_count: 5,
            ..in_progress
        };
        let msg = gift_event_to_message(&finished).expect("gift msg");
        assert!(msg.is_donation);
        assert_eq!(msg.donation_text.as_deref(), Some("Rose ×5"));
    }

    #[tokio::test]
    #[ignore = "Requires a live TikTok channel via LIVE_TIKTOK_CHANNEL env var"]
    async fn live_smoke_test_tiktok_stream() {
        let raw = std::env::var("LIVE_TIKTOK_CHANNEL").expect("Set LIVE_TIKTOK_CHANNEL");
        let channel = crate::utils::parse_stream_url(&raw)
            .map(|p| p.channel)
            .unwrap_or_else(|| raw.trim_start_matches('@').to_string());
        println!("Resolving TikTok Live session for: @{channel}");
        let (config, room_id, ttwid, user_agent) = resolve_tiktok_session(&channel)
            .await
            .expect("resolve TikTok Live session");
        println!("Resolved room_id={room_id}! Opening WebSocket...");
        let tz = system_timezone();
        let ws_url = build_tiktok_ws_url(&room_id, &tz, &config);
        let cookie = config.ws_cookie(&ttwid);
        let accept_language = config.accept_language();

        let (ev_tx, mut ev_rx) = mpsc::channel::<TikTokLiveEvent>(256);
        let ws_handle = tokio::spawn(async move {
            let ws_session = WsSession {
                url: &ws_url,
                cookies: &cookie,
                user_agent: &user_agent,
                room_id: &room_id,
                heartbeat_interval: config.heartbeat_interval,
                stale_timeout: config.stale_timeout,
                proxy: config.proxy.as_deref(),
                accept_language: &accept_language,
            };
            if let Err(e) = run_websocket(&ws_session, ev_tx).await {
                println!("[TT WS ERR] {e}");
            }
        });

        let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
        let mut received = 0usize;
        while tokio::time::Instant::now() < deadline && received < 5 {
            match tokio::time::timeout(Duration::from_secs(5), ev_rx.recv()).await {
                Ok(Some(TikTokLiveEvent::Chat(c))) => {
                    if let Some(m) = chat_event_to_message(&c, &HashMap::new()) {
                        println!("[TT CHAT] {}: {}", m.author_name, m.raw_text);
                        received += 1;
                    }
                }
                Ok(Some(TikTokLiveEvent::Gift(g))) => {
                    if let Some(m) = gift_event_to_message(&g) {
                        println!("[TT GIFT] {}: {:?}", m.author_name, m.donation_text);
                        received += 1;
                    }
                }
                Ok(Some(other)) => {
                    println!("[TT EV] {:?}", std::mem::discriminant(&other));
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }
        ws_handle.abort();
        println!("Received {received} TikTok chat/gift messages.");
    }
}
