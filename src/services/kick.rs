use futures_util::{SinkExt, StreamExt};
use jiff::ZonedDateTime;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use uuid::Uuid;

use crate::emotes::{read_response_bytes_limited, tokenize_message, EmoteStore};
use crate::services::{
    next_backoff, send_chat_message, sleep_or_cancel, INITIAL_RECONNECT_DELAY, MAX_RECONNECT_DELAY,
};
use crate::types::{AppEvent, ChatMessage, EmoteData, Platform, ReplyTo, StreamStatus};
use crate::utils::{ensure_readable_color, hash_color};

const MAX_KICK_JSON_BYTES: usize = 2 * 1024 * 1024; // 2 MiB
                                                    // Fallback public Pusher WebSocket URL if dynamic negotiation fails temporarily.
const FALLBACK_KICK_PUSHER_URL: &str = "wss://ws-us2.pusher.com/app/34bf7a0ff419a2a775b9?protocol=7&client=js&version=8.4.0-rc2&flash=false";

fn parse_kick_target(target: &str) -> (&str, Option<u64>) {
    if let Some((slug, id_str)) = target.split_once('#') {
        if let Ok(chatroom_id) = id_str.parse::<u64>() {
            if chatroom_id > 0 {
                return (slug, Some(chatroom_id));
            }
        }
    }
    (target, None)
}

pub async fn run(
    channel_target: String,
    stream_id: String,
    tx: mpsc::Sender<AppEvent>,
    mut cancel_rx: watch::Receiver<bool>,
    ctx: egui::Context,
    emotes: EmoteStore,
) {
    let (slug_part, explicit_chatroom_id) = parse_kick_target(&channel_target);
    let channel_slug = slug_part.to_string();
    if !is_valid_kick_slug(&channel_slug) {
        let _ = tx.try_send(AppEvent::Status {
            stream_id,
            status: StreamStatus::Error("Invalid Kick channel slug".to_string()),
        });
        ctx.request_repaint();
        return;
    }

    let channel_key = format!("kick:{channel_slug}");
    let mut cached_channel: Option<KickChannelInfo> =
        explicit_chatroom_id.map(|chatroom_id| KickChannelInfo {
            channel_id: chatroom_id,
            chatroom_id,
            user_id: None,
        });
    let mut cached_ws_url: Option<String> = None;
    let mut loaded_channel_emotes = false;
    let mut backoff = INITIAL_RECONNECT_DELAY;

    while !*cancel_rx.borrow() {
        let _ = tx.try_send(AppEvent::Status {
            stream_id: stream_id.clone(),
            status: StreamStatus::Connecting,
        });
        ctx.request_repaint();

        let channel_info = match cached_channel {
            Some(info) => info,
            None => match get_kick_channel_info(&channel_slug).await {
                Ok(info) => {
                    cached_channel = Some(info);
                    info
                }
                Err(e) => {
                    let hint = if e.contains("403") {
                        format!(
                            "{e} — tip: kick.com/{channel_slug}#<chatroom_id> (retrying in {}s)",
                            backoff.as_secs()
                        )
                    } else {
                        format!("{e} (retrying in {}s)", backoff.as_secs())
                    };
                    let _ = tx.try_send(AppEvent::Status {
                        stream_id: stream_id.clone(),
                        status: StreamStatus::Error(hint),
                    });
                    ctx.request_repaint();
                    if sleep_or_cancel(backoff, &mut cancel_rx).await {
                        break;
                    }
                    backoff = next_backoff(backoff);
                    continue;
                }
            },
        };

        if !loaded_channel_emotes {
            loaded_channel_emotes = true;
            if let Some(uid) = channel_info.user_id {
                let emotes_clone = emotes.clone();
                let slug_clone = channel_slug.clone();
                tokio::spawn(async move {
                    emotes_clone
                        .load_kick_channel_emotes(&uid.to_string(), &slug_clone)
                        .await;
                });
            }
        }
        let chatroom_id = channel_info.chatroom_id;

        let ws_url = match cached_ws_url.clone() {
            Some(url) => url,
            None => match negotiate_kick_pusher_url(channel_info.channel_id).await {
                Ok(url) => {
                    cached_ws_url = Some(url.clone());
                    url
                }
                Err(_) => {
                    let fallback = FALLBACK_KICK_PUSHER_URL.to_string();
                    cached_ws_url = Some(fallback.clone());
                    fallback
                }
            },
        };

        let ws_stream = match connect_async(&ws_url).await {
            Ok((s, _)) => s,
            Err(e) => {
                let _ = tx.try_send(AppEvent::Status {
                    stream_id: stream_id.clone(),
                    status: StreamStatus::Error(format!(
                        "WebSocket error (reintentando en {}s): {e}",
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

        let (mut write, mut read) = ws_stream.split();

        let subscribe_msg = json!({
            "event": "pusher:subscribe",
            "data": {
                "auth": "",
                "channel": format!("chatrooms.{chatroom_id}.v2")
            }
        });

        if let Err(e) = write.send(Message::Text(subscribe_msg.to_string())).await {
            let _ = tx.try_send(AppEvent::Status {
                stream_id: stream_id.clone(),
                status: StreamStatus::Error(format!(
                    "Subscribe error (reintentando en {}s): {e}",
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

        let mut disconnect_reason: Option<String> = None;

        loop {
            tokio::select! {
                _ = cancel_rx.changed() => {
                    if *cancel_rx.borrow() {
                        let _ = write.close().await;
                        break;
                    }
                }
                msg = read.next() => {
                    match msg {
                        Some(Ok(Message::Text(text))) => {
                            if let Ok(val) = serde_json::from_str::<Value>(&text) {
                                let event = val.get("event").and_then(|e| e.as_str()).unwrap_or("");
                                match event {
                                    "pusher_internal:subscription_succeeded" => {
                                        backoff = INITIAL_RECONNECT_DELAY;
                                        let _ = tx.try_send(AppEvent::Status {
                                            stream_id: stream_id.clone(),
                                            status: StreamStatus::Connected,
                                        });
                                        ctx.request_repaint();
                                    }
                                    "pusher:ping" => {
                                        let pong = json!({ "event": "pusher:pong", "data": {} });
                                        let _ = write.send(Message::Text(pong.to_string())).await;
                                    }
                                    "pusher:error" => {
                                        cached_ws_url = None;
                                        let msg_err = parse_pusher_data(&val)
                                            .and_then(|d| {
                                                d.get("message")
                                                    .and_then(|m| m.as_str())
                                                    .map(|s| s.to_string())
                                            })
                                            .unwrap_or_else(|| "Pusher error".to_string());
                                        disconnect_reason = Some(msg_err);
                                        break;
                                    }
                                    "App\\Events\\ChatMessageEvent" => {
                                        if let Some(d) = parse_pusher_data(&val) {
                                            let emote_map = emotes.get_emotes_for_channel(&channel_key).await;
                                            if let Some(chat_msg) = parse_kick_message(&d, &emote_map) {
                                                send_chat_message(&tx, chat_msg);
                                                ctx.request_repaint();
                                            }
                                        }
                                    }
                                    "App\\Events\\SubscriptionEvent" => {
                                        if let Some(d) = parse_pusher_data(&val) {
                                            if let Some(chat_msg) = parse_kick_subscription(&d) {
                                                send_chat_message(&tx, chat_msg);
                                                ctx.request_repaint();
                                            }
                                        }
                                    }
                                    "App\\Events\\GiftedSubscriptionsEvent" => {
                                        if let Some(d) = parse_pusher_data(&val) {
                                            if let Some(chat_msg) = parse_kick_gifted_subscriptions(&d) {
                                                send_chat_message(&tx, chat_msg);
                                                ctx.request_repaint();
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Some(Ok(Message::Ping(data))) => {
                            let _ = write.send(Message::Pong(data)).await;
                        }
                        Some(Ok(Message::Close(_))) | None => {
                            disconnect_reason = Some("Conexión cerrada por el servidor".to_string());
                            break;
                        }
                        Some(Err(e)) => {
                            disconnect_reason = Some(format!("Connection error: {e}"));
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }

        if *cancel_rx.borrow() {
            break;
        }

        if backoff >= MAX_RECONNECT_DELAY {
            if explicit_chatroom_id.is_none() {
                cached_channel = None;
            }
            cached_ws_url = None;
        }

        if let Some(reason) = disconnect_reason {
            let _ = tx.try_send(AppEvent::Status {
                stream_id: stream_id.clone(),
                status: StreamStatus::Error(format!(
                    "{reason} (reintentando en {}s)",
                    backoff.as_secs()
                )),
            });
            ctx.request_repaint();
        }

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

fn is_valid_kick_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

#[derive(Debug, Clone, Copy)]
struct KickChannelInfo {
    channel_id: u64,
    chatroom_id: u64,
    user_id: Option<u64>,
}

fn kick_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36")
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())
}

fn is_safe_pusher_cluster(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn is_safe_pusher_key(s: &str) -> bool {
    (8..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn parse_pusher_connection_url(data: &Value) -> Option<String> {
    let connections = data.pointer("/data/connections")?.as_array()?;
    for conn in connections {
        if conn.get("provider").and_then(|p| p.as_str()) != Some("pusher") {
            continue;
        }
        let creds = conn.get("credentials")?;
        let app_key = creds.get("app_key").and_then(|k| k.as_str())?;
        let cluster = creds.get("cluster").and_then(|c| c.as_str())?;
        if is_safe_pusher_key(app_key) && is_safe_pusher_cluster(cluster) {
            return Some(format!(
                "wss://ws-{cluster}.pusher.com/app/{app_key}?protocol=7&client=js&version=8.4.0-rc2&flash=false"
            ));
        }
    }
    None
}

async fn negotiate_kick_pusher_url(channel_id: u64) -> Result<String, String> {
    let client = kick_http_client()?;
    let url = format!("https://web.kick.com/api/v1/realtime/channels/{channel_id}/chat/connection");
    let body = json!({
        "client": {
            "id": Uuid::new_v4().to_string(),
            "type": "web"
        },
        "capabilities": {
            "accepted_providers": [
                { "provider": "pusher" }
            ]
        }
    });

    let resp = client
        .post(&url)
        .header(reqwest::header::ACCEPT, "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Kick realtime negotiation error: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Kick realtime negotiation HTTP {status}"));
    }
    let bytes = read_response_bytes_limited(resp, MAX_KICK_JSON_BYTES)
        .await
        .ok_or_else(|| "Kick realtime response too large".to_string())?;
    let data: Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Invalid JSON from Kick realtime endpoint".to_string())?;
    parse_pusher_connection_url(&data).ok_or_else(|| {
        "Kick realtime response did not provide valid Pusher credentials".to_string()
    })
}

async fn get_kick_channel_info(slug: &str) -> Result<KickChannelInfo, String> {
    if !is_valid_kick_slug(slug) {
        return Err("Invalid Kick channel slug".to_string());
    }

    let client = kick_http_client()?;

    let mut last_err = format!("Could not get chatroom ID for {slug}");
    for version in ["v2", "v1"] {
        let url = format!("https://kick.com/api/{version}/channels/{slug}");
        match client
            .get(&url)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if !status.is_success() {
                    last_err = format!("Kick API {version} HTTP {status} for {slug}");
                    continue;
                }
                if let Some(bytes) = read_response_bytes_limited(resp, MAX_KICK_JSON_BYTES).await {
                    if let Ok(data) = serde_json::from_slice::<Value>(&bytes) {
                        if let Some(chatroom_id) = data
                            .get("chatroom")
                            .and_then(|c| c.get("id"))
                            .and_then(|i| i.as_u64())
                            .or_else(|| data.get("chatroom_id").and_then(|i| i.as_u64()))
                        {
                            let channel_id = data
                                .get("id")
                                .and_then(|i| i.as_u64())
                                .unwrap_or(chatroom_id);
                            let user_id = data
                                .get("user_id")
                                .and_then(|i| i.as_u64())
                                .or_else(|| data.pointer("/user/id").and_then(|i| i.as_u64()));
                            return Ok(KickChannelInfo {
                                channel_id,
                                chatroom_id,
                                user_id,
                            });
                        }
                    }
                }
            }
            Err(e) => {
                last_err = format!("Kick API {version} request error: {e}");
            }
        }
    }
    Err(last_err)
}

fn parse_kick_message(msg: &Value, emote_map: &HashMap<String, EmoteData>) -> Option<ChatMessage> {
    let msg_type = msg
        .get("type")
        .and_then(|t| t.as_str())
        .unwrap_or("message");
    if msg_type != "message" && msg_type != "reply" {
        return None;
    }

    let sender = msg.get("sender")?;
    let identity = sender.get("identity").unwrap_or(&Value::Null);

    let author_name = sender
        .get("username")
        .and_then(|u| u.as_str())
        .unwrap_or("Anonymous")
        .to_string();
    let author_color =
        ensure_readable_color(identity.get("color").and_then(|c| c.as_str()), &author_name);

    let mut is_owner = false;
    let mut is_moderator = false;
    if let Some(arr) = identity.get("badges").and_then(|b| b.as_array()) {
        for b in arr {
            let b_type = b.get("type").and_then(|t| t.as_str()).unwrap_or("");
            if b_type == "broadcaster" {
                is_owner = true;
            } else if b_type == "moderator" {
                is_moderator = true;
            }
        }
    }

    let content = msg
        .get("content")
        .and_then(|c| c.as_str())
        .unwrap_or("")
        .to_string();

    let tokens = tokenize_message(&content, Platform::Kick, emote_map, None);

    let replied_obj = msg
        .get("replied_to")
        .or_else(|| msg.get("reply"))
        .or_else(|| msg.get("reply_to"))
        .or_else(|| {
            msg.get("metadata")
                .and_then(|m| m.get("reply").or_else(|| m.get("replied_to")))
        });

    let reply_to = replied_obj.map(|r| ReplyTo {
        user: r
            .get("sender")
            .and_then(|s| s.get("username"))
            .or_else(|| r.get("username"))
            .and_then(|u| u.as_str())
            .unwrap_or("Unknown")
            .to_string(),
        text: r
            .get("content")
            .or_else(|| r.get("message"))
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .to_string(),
    });

    Some(ChatMessage {
        platform: Platform::Kick,
        author_name,
        author_color,
        is_owner,
        is_moderator,
        tokens,
        raw_text: content,
        timestamp: ZonedDateTime::now(),
        is_donation: false,
        donation_text: None,
        reply_to,
    })
}

fn parse_pusher_data(val: &Value) -> Option<Value> {
    match val.get("data") {
        Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok(),
        Some(v) => Some(v.clone()),
        None => None,
    }
}

fn parse_kick_subscription(data: &Value) -> Option<ChatMessage> {
    let username = data
        .get("username")
        .and_then(|u| u.as_str())
        .filter(|s| !s.trim().is_empty())?
        .to_string();
    let months = data.get("months").and_then(|m| m.as_u64()).unwrap_or(1);
    let donation_text = if months > 1 {
        format!("se ha resuscrito ({months} meses)")
    } else {
        "se ha suscrito".to_string()
    };

    Some(ChatMessage {
        platform: Platform::Kick,
        author_color: hash_color(&username),
        author_name: username,
        is_owner: false,
        is_moderator: false,
        tokens: Vec::new(),
        raw_text: String::new(),
        timestamp: ZonedDateTime::now(),
        is_donation: true,
        donation_text: Some(donation_text),
        reply_to: None,
    })
}

fn parse_kick_gifted_subscriptions(data: &Value) -> Option<ChatMessage> {
    let gifter = data
        .get("gifter_username")
        .and_then(|u| u.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Anónimo")
        .to_string();

    let recipients: Vec<&str> = data
        .get("gifted_usernames")
        .and_then(|a| a.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();

    let donation_text = match recipients.len() {
        0 => "ha regalado una suscripción".to_string(),
        1 => format!("ha regalado 1 suscripción a {}", recipients[0]),
        n => format!("ha regalado {n} suscripciones"),
    };

    Some(ChatMessage {
        platform: Platform::Kick,
        author_color: hash_color(&gifter),
        author_name: gifter,
        is_owner: false,
        is_moderator: false,
        tokens: Vec::new(),
        raw_text: String::new(),
        timestamp: ZonedDateTime::now(),
        is_donation: true,
        donation_text: Some(donation_text),
        reply_to: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MessageToken;

    #[test]
    fn parses_kick_chat_message_with_badges_and_reply() {
        let payload = json!({
            "type": "reply",
            "content": "buena jugada [emote:42:Pog]",
            "sender": {
                "username": "KickMod",
                "identity": {
                    "color": "#53FC18",
                    "badges": [{ "type": "moderator" }]
                }
            },
            "replied_to": {
                "sender": { "username": "OriginalUser" },
                "content": "mira esto"
            }
        });

        let msg = parse_kick_message(&payload, &HashMap::new()).expect("valid kick msg");
        assert_eq!(msg.platform, Platform::Kick);
        assert_eq!(msg.author_name, "KickMod");
        assert!(msg.is_moderator);
        assert!(!msg.is_owner);
        assert!(matches!(&msg.tokens[1], MessageToken::Emote(e) if e.name == "Pog"));
        let reply = msg.reply_to.expect("expected reply");
        assert_eq!(reply.user, "OriginalUser");
        assert_eq!(reply.text, "mira esto");
    }

    #[test]
    fn parses_kick_subscriptions_and_gifts() {
        let sub = parse_kick_subscription(&json!({ "username": "Alice", "months": 1 })).unwrap();
        assert!(sub.is_donation);
        assert_eq!(sub.author_name, "Alice");
        assert_eq!(sub.donation_text.as_deref(), Some("se ha suscrito"));

        let resub = parse_kick_subscription(&json!({ "username": "Bob", "months": 4 })).unwrap();
        assert_eq!(
            resub.donation_text.as_deref(),
            Some("se ha resuscrito (4 meses)")
        );

        let gift1 = parse_kick_gifted_subscriptions(&json!({
            "gifter_username": "Patron",
            "gifted_usernames": ["LuckyOne"]
        }))
        .unwrap();
        assert!(gift1.is_donation);
        assert_eq!(
            gift1.donation_text.as_deref(),
            Some("ha regalado 1 suscripción a LuckyOne")
        );

        let gift5 = parse_kick_gifted_subscriptions(&json!({
            "gifter_username": "Whale",
            "gifted_usernames": ["u1", "u2", "u3", "u4", "u5"]
        }))
        .unwrap();
        assert_eq!(
            gift5.donation_text.as_deref(),
            Some("ha regalado 5 suscripciones")
        );
    }

    #[test]
    fn parses_negotiated_pusher_credentials_safely() {
        let ok = json!({
            "data": {
                "connections": [{
                    "provider": "pusher",
                    "credentials": {
                        "app_key": "34bf7a0ff419a2a775b9",
                        "cluster": "us2"
                    }
                }]
            }
        });
        assert_eq!(
            parse_pusher_connection_url(&ok).as_deref(),
            Some("wss://ws-us2.pusher.com/app/34bf7a0ff419a2a775b9?protocol=7&client=js&version=8.4.0-rc2&flash=false")
        );

        let evil = json!({
            "data": {
                "connections": [{
                    "provider": "pusher",
                    "credentials": {
                        "app_key": "34bf7a0ff419a2a775b9",
                        "cluster": "evil.example#"
                    }
                }]
            }
        });
        assert!(parse_pusher_connection_url(&evil).is_none());
        assert_eq!(parse_kick_target("kodd#4918022"), ("kodd", Some(4918022)));
        assert_eq!(parse_kick_target("kodd"), ("kodd", None));
        assert_eq!(parse_kick_target("kodd#0"), ("kodd#0", None));
    }
}
