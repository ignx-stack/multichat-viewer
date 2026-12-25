use futures_util::{SinkExt, StreamExt};
use jiff::ZonedDateTime;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::emotes::{read_response_bytes_limited, tokenize_message, EmoteStore};
use crate::services::{
    next_backoff, send_chat_message, sleep_or_cancel, INITIAL_RECONNECT_DELAY, MAX_RECONNECT_DELAY,
};
use crate::types::{AppEvent, ChatMessage, EmoteData, Platform, ReplyTo, StreamStatus};
use crate::utils::{ensure_readable_color, hash_color};

const MAX_KICK_JSON_BYTES: usize = 2 * 1024 * 1024; // 2 MiB

pub async fn run(
    channel_slug: String,
    stream_id: String,
    tx: mpsc::Sender<AppEvent>,
    mut cancel_rx: watch::Receiver<bool>,
    ctx: egui::Context,
    emotes: EmoteStore,
) {
    if !is_valid_kick_slug(&channel_slug) {
        let _ = tx.try_send(AppEvent::Status {
            stream_id,
            status: StreamStatus::Error("Invalid Kick channel slug".to_string()),
        });
        ctx.request_repaint();
        return;
    }

    // Public Pusher WebSocket app key used by Kick's public web client (not a private credential).
    let url = "wss://ws-us2.pusher.com/app/32cbd69e4b950bf97679?protocol=7&client=js&version=8.4.0-rc2&flash=false";
    let channel_key = format!("kick:{channel_slug}");
    let mut cached_channel: Option<KickChannelInfo> = None;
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
                    let _ = tx.try_send(AppEvent::Status {
                        stream_id: stream_id.clone(),
                        status: StreamStatus::Error(format!(
                            "{e} (retrying in {}s)",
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

        let ws_stream = match connect_async(url).await {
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
            cached_channel = None;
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
    chatroom_id: u64,
    user_id: Option<u64>,
}

async fn get_kick_channel_info(slug: &str) -> Result<KickChannelInfo, String> {
    if !is_valid_kick_slug(slug) {
        return Err("Invalid Kick channel slug".to_string());
    }

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36")
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    for version in ["v2", "v1"] {
        let url = format!("https://kick.com/api/{version}/channels/{slug}");
        if let Ok(resp) = client.get(&url).send().await {
            if let Some(bytes) = read_response_bytes_limited(resp, MAX_KICK_JSON_BYTES).await {
                if let Ok(data) = serde_json::from_slice::<Value>(&bytes) {
                    if let Some(chatroom_id) = data
                        .get("chatroom")
                        .and_then(|c| c.get("id"))
                        .and_then(|i| i.as_u64())
                        .or_else(|| data.get("chatroom_id").and_then(|i| i.as_u64()))
                    {
                        let user_id = data
                            .get("user_id")
                            .and_then(|i| i.as_u64())
                            .or_else(|| data.pointer("/user/id").and_then(|i| i.as_u64()));
                        return Ok(KickChannelInfo {
                            chatroom_id,
                            user_id,
                        });
                    }
                }
            }
        }
    }
    Err(format!("Could not get chatroom ID for {slug}"))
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
}
