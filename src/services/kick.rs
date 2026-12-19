use std::collections::HashMap;
use std::time::Duration;
use chrono::Local;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use uuid::Uuid;

use crate::emotes::{tokenize_message, EmoteStore};
use crate::types::{AppEvent, BadgeData, ChatMessage, EmoteData, Platform, ReplyTo, StreamStatus};
use crate::utils::ensure_readable_color;

pub async fn run(
    channel_slug: String,
    stream_id: String,
    tx: mpsc::UnboundedSender<AppEvent>,
    mut cancel_rx: watch::Receiver<bool>,
    ctx: egui::Context,
    emotes: EmoteStore,
) {
    let _ = tx.send(AppEvent::Status {
        stream_id: stream_id.clone(),
        status: StreamStatus::Connecting,
    });
    ctx.request_repaint();

    let chatroom_id = match get_chatroom_id(&channel_slug).await {
        Ok(id) => id,
        Err(e) => {
            let _ = tx.send(AppEvent::Status {
                stream_id,
                status: StreamStatus::Error(e),
            });
            ctx.request_repaint();
            return;
        }
    };

    // Public Pusher WebSocket app key used by Kick's public web client (not a private credential).
    let url = "wss://ws-us2.pusher.com/app/32cbd69e4b950bf97679?protocol=7&client=js&version=8.4.0-rc2&flash=false";
    let (ws_stream, _) = match connect_async(url).await {
        Ok(s) => s,
        Err(e) => {
            let _ = tx.send(AppEvent::Status {
                stream_id,
                status: StreamStatus::Error(format!("WebSocket error: {e}")),
            });
            ctx.request_repaint();
            return;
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
        let _ = tx.send(AppEvent::Status {
            stream_id,
            status: StreamStatus::Error(format!("Subscribe error: {e}")),
        });
        ctx.request_repaint();
        return;
    }

    let channel_key = format!("kick:{channel_slug}");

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
                                    let _ = tx.send(AppEvent::Status {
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
                                    let data_val = match val.get("data") {
                                        Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok(),
                                        Some(v) => Some(v.clone()),
                                        None => None,
                                    };
                                    if let Some(d) = data_val {
                                        let emote_map = emotes.get_emotes_for_channel(&channel_key).await;
                                        if let Some(chat_msg) = parse_kick_message(&d, &channel_slug, &emote_map) {
                                            let _ = tx.send(AppEvent::Message(chat_msg));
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
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(e)) => {
                        let _ = tx.send(AppEvent::Status {
                            stream_id,
                            status: StreamStatus::Error(format!("Connection error: {e}")),
                        });
                        ctx.request_repaint();
                        return;
                    }
                    _ => {}
                }
            }
        }
    }

    let _ = tx.send(AppEvent::Status {
        stream_id,
        status: StreamStatus::Disconnected,
    });
    ctx.request_repaint();
}

async fn get_chatroom_id(slug: &str) -> Result<u64, String> {
    if slug.is_empty()
        || slug.len() > 64
        || !slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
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
            if resp.status().is_success() {
                if let Ok(data) = resp.json::<Value>().await {
                    if let Some(id) = data
                        .get("chatroom")
                        .and_then(|c| c.get("id"))
                        .and_then(|i| i.as_u64())
                        .or_else(|| data.get("chatroom_id").and_then(|i| i.as_u64()))
                    {
                        return Ok(id);
                    }
                }
            }
        }
    }
    Err(format!("Could not get chatroom ID for {slug}"))
}

fn parse_kick_message(
    msg: &Value,
    channel_slug: &str,
    emote_map: &HashMap<String, EmoteData>,
) -> Option<ChatMessage> {
    let msg_type = msg.get("type").and_then(|t| t.as_str()).unwrap_or("message");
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
    let author_color = ensure_readable_color(
        identity.get("color").and_then(|c| c.as_str()),
        &author_name,
    );

    let mut badges = Vec::new();
    let mut is_moderator = false;
    let mut is_subscriber = false;
    if let Some(arr) = identity.get("badges").and_then(|b| b.as_array()) {
        for b in arr {
            let b_type = b.get("type").and_then(|t| t.as_str()).unwrap_or("unknown");
            let label = b
                .get("text")
                .and_then(|t| t.as_str())
                .unwrap_or(b_type)
                .to_string();
            if b_type == "moderator" {
                is_moderator = true;
            } else if b_type == "subscriber" {
                is_subscriber = true;
            }
            badges.push(BadgeData {
                badge_type: b_type.to_string(),
                label,
            });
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
        .or_else(|| msg.get("metadata").and_then(|m| m.get("reply").or_else(|| m.get("replied_to"))));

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
        id: msg
            .get("id")
            .and_then(|i| i.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| Uuid::new_v4().to_string()),
        platform: Platform::Kick,
        channel: channel_slug.to_string(),
        author_name,
        author_color,
        badges,
        is_owner: false,
        is_moderator,
        is_subscriber,
        tokens,
        raw_text: content,
        timestamp: Local::now(),
        is_donation: false,
        donation_text: None,
        reply_to,
    })
}
