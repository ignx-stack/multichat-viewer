use jiff::ZonedDateTime;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT_LANGUAGE, COOKIE, USER_AGENT};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

use crate::emotes::{
    is_allowed_emote_url, read_response_bytes_limited, tokenize_text_with_emotes, EmoteStore,
};
use crate::services::{next_backoff, send_chat_message, sleep_or_cancel, INITIAL_RECONNECT_DELAY};
use crate::types::{AppEvent, ChatMessage, EmoteData, MessageToken, Platform, StreamStatus};
use crate::utils::hash_color;

const MAX_YT_HTML_BYTES: usize = 16 * 1024 * 1024; // 16 MiB
const MAX_YT_JSON_BYTES: usize = 4 * 1024 * 1024; // 4 MiB
const MIN_YT_POLL_MS: u64 = 1000;
const MAX_YT_POLL_MS: u64 = 60_000;

fn clamp_yt_timeout_ms(raw: Option<u64>) -> u64 {
    raw.unwrap_or(5000).clamp(MIN_YT_POLL_MS, MAX_YT_POLL_MS)
}

fn yt_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        USER_AGENT,
        HeaderValue::from_static("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36"),
    );
    headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static("en-US,en;q=0.9"));
    headers.insert(
        COOKIE,
        HeaderValue::from_static("CONSENT=YES+cb.20210328-17-p0.en+FX+478;"),
    );
    headers
}

pub async fn run(
    target: String,
    stream_id: String,
    tx: mpsc::Sender<AppEvent>,
    mut cancel_rx: watch::Receiver<bool>,
    ctx: egui::Context,
    emotes: EmoteStore,
) {
    let client = match reqwest::Client::builder()
        .default_headers(yt_headers())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(15))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = tx.try_send(AppEvent::Status {
                stream_id,
                status: StreamStatus::Error(e.to_string()),
            });
            ctx.request_repaint();
            return;
        }
    };

    let mut backoff = INITIAL_RECONNECT_DELAY;
    let mut fetched_oembed_for: Option<String> = None;

    while !*cancel_rx.borrow() {
        let _ = tx.try_send(AppEvent::Status {
            stream_id: stream_id.clone(),
            status: StreamStatus::Connecting,
        });
        ctx.request_repaint();

        let video_id = if target.starts_with('@') {
            match resolve_handle_live_video_id(&client, &target).await {
                Ok(vid) => vid,
                Err(e) => {
                    let _ = tx.try_send(AppEvent::Status {
                        stream_id: stream_id.clone(),
                        status: StreamStatus::Error(format!(
                            "{e} (reintentando en {}s)",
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
            }
        } else {
            target.clone()
        };

        // Fetch channel name asynchronously via oEmbed (once per resolved video ID)
        if fetched_oembed_for.as_deref() != Some(video_id.as_str()) {
            fetched_oembed_for = Some(video_id.clone());
            let client_clone = client.clone();
            let vid = video_id.clone();
            let sid = stream_id.clone();
            let tx_clone = tx.clone();
            let ctx_clone = ctx.clone();
            tokio::spawn(async move {
                let url = format!(
                    "https://www.youtube.com/oembed?url=https://www.youtube.com/watch?v={vid}&format=json"
                );
                if let Ok(resp) = client_clone.get(&url).send().await {
                    if let Some(bytes) = read_response_bytes_limited(resp, MAX_YT_JSON_BYTES).await
                    {
                        if let Ok(data) = serde_json::from_slice::<Value>(&bytes) {
                            if let Some(author) = data.get("author_name").and_then(|a| a.as_str()) {
                                let _ = tx_clone.try_send(AppEvent::Metadata {
                                    stream_id: sid,
                                    channel_name: Some(author.to_string()),
                                    twitch_user_id: None,
                                });
                                ctx_clone.request_repaint();
                            }
                        }
                    }
                }
            });
        }

        let page_url = format!("https://www.youtube.com/live_chat?v={video_id}");
        let html = match client.get(&page_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                match read_response_bytes_limited(resp, MAX_YT_HTML_BYTES).await {
                    Some(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                    None => {
                        let _ = tx.try_send(AppEvent::Status {
                            stream_id: stream_id.clone(),
                            status: StreamStatus::Error(format!(
                                "Live chat response too large or failed (reintentando en {}s)",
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
                }
            }
            Ok(resp) => {
                let _ = tx.try_send(AppEvent::Status {
                    stream_id: stream_id.clone(),
                    status: StreamStatus::Error(format!(
                        "HTTP {} (reintentando en {}s)",
                        resp.status(),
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
            Err(e) => {
                let _ = tx.try_send(AppEvent::Status {
                    stream_id: stream_id.clone(),
                    status: StreamStatus::Error(format!(
                        "Request error (reintentando en {}s): {e}",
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

        let (mut continuation, api_key) = match extract_live_chat_data(&html) {
            Ok(pair) => pair,
            Err(e) => {
                let _ = tx.try_send(AppEvent::Status {
                    stream_id: stream_id.clone(),
                    status: StreamStatus::Error(format!(
                        "{e} (reintentando en {}s)",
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

        backoff = INITIAL_RECONNECT_DELAY;
        let _ = tx.try_send(AppEvent::Status {
            stream_id: stream_id.clone(),
            status: StreamStatus::Connected,
        });
        ctx.request_repaint();

        let api_url =
            format!("https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?key={api_key}");
        let channel_key = format!("youtube:{video_id}");

        if let Some(yt_channel_id) = extract_youtube_channel_id(&html) {
            let emotes_clone = emotes.clone();
            let vid = video_id.clone();
            tokio::spawn(async move {
                emotes_clone
                    .load_youtube_channel_emotes(&yt_channel_id, &vid)
                    .await;
            });
        }

        while let Some(cont_token) = continuation {
            if *cancel_rx.borrow() {
                break;
            }

            let body = json!({
                "context": { "client": { "clientName": "WEB", "clientVersion": "2.20240101.00.00" } },
                "continuation": cont_token
            });

            let wait_ms = match client.post(&api_url).json(&body).send().await {
                Ok(resp) if resp.status().is_success() => {
                    let parsed_json = read_response_bytes_limited(resp, MAX_YT_JSON_BYTES)
                        .await
                        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
                    if let Some(data) = parsed_json {
                        let actions = data
                            .pointer("/continuationContents/liveChatContinuation/actions")
                            .and_then(|a| a.as_array());
                        if let Some(actions) = actions {
                            let emote_map = emotes.get_emotes_for_channel(&channel_key).await;
                            for action in actions {
                                if let Some(chat_msg) = parse_yt_action(action, &emote_map) {
                                    send_chat_message(&tx, chat_msg);
                                    ctx.request_repaint();
                                }
                            }
                        }

                        let cont = data
                            .pointer("/continuationContents/liveChatContinuation/continuations/0");
                        continuation = cont
                            .and_then(|c| {
                                c.pointer("/timedContinuationData/continuation")
                                    .or_else(|| {
                                        c.pointer("/invalidationContinuationData/continuation")
                                    })
                                    .or_else(|| c.pointer("/reloadContinuationData/continuation"))
                            })
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());

                        let raw_timeout = cont
                            .and_then(|c| {
                                c.pointer("/timedContinuationData/timeoutMs").or_else(|| {
                                    c.pointer("/invalidationContinuationData/timeoutMs")
                                })
                            })
                            .and_then(|v| v.as_u64());
                        clamp_yt_timeout_ms(raw_timeout)
                    } else {
                        continuation = Some(cont_token);
                        10000
                    }
                }
                _ => {
                    continuation = Some(cont_token);
                    10000
                }
            };

            if sleep_or_cancel(Duration::from_millis(wait_ms), &mut cancel_rx).await {
                break;
            }
        }

        if *cancel_rx.borrow() {
            break;
        }

        let _ = tx.try_send(AppEvent::Status {
            stream_id: stream_id.clone(),
            status: StreamStatus::Error(format!(
                "Live chat session ended (reintentando en {}s)",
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

async fn resolve_handle_live_video_id(
    client: &reqwest::Client,
    handle: &str,
) -> Result<String, String> {
    if !handle.starts_with('@')
        || handle.len() < 3
        || handle.len() > 65
        || !handle[1..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
    {
        return Err("Invalid YouTube handle".to_string());
    }
    let url = format!("https://www.youtube.com/{handle}/live");
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Handle lookup failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} resolving {handle}", resp.status()));
    }
    let bytes = read_response_bytes_limited(resp, MAX_YT_HTML_BYTES)
        .await
        .ok_or_else(|| format!("Response too large or failed resolving {handle}"))?;
    let html = String::from_utf8_lossy(&bytes);
    extract_live_video_id_from_html(&html).ok_or_else(|| format!("{handle} is not currently live"))
}

fn extract_live_video_id_from_html(html: &str) -> Option<String> {
    static CANONICAL_RE: OnceLock<Regex> = OnceLock::new();
    static VIDEO_ID_RE: OnceLock<Regex> = OnceLock::new();

    let canonical_re = CANONICAL_RE.get_or_init(|| {
        Regex::new(r#"<link[^>]+rel="canonical"[^>]+href="https://www\.youtube\.com/watch\?v=([a-zA-Z0-9_-]{11})""#).unwrap()
    });
    if let Some(caps) = canonical_re.captures(html) {
        return Some(caps[1].to_string());
    }
    let vid_re =
        VIDEO_ID_RE.get_or_init(|| Regex::new(r#""videoId":"([a-zA-Z0-9_-]{11})""#).unwrap());
    vid_re.captures(html).map(|c| c[1].to_string())
}

fn extract_youtube_channel_id(html: &str) -> Option<String> {
    static EXT_CH_RE: OnceLock<Regex> = OnceLock::new();
    static CH_RE: OnceLock<Regex> = OnceLock::new();

    let ext_re = EXT_CH_RE
        .get_or_init(|| Regex::new(r#""externalChannelId":"(UC[a-zA-Z0-9_-]{20,30})""#).unwrap());
    if let Some(caps) = ext_re.captures(html) {
        return Some(caps[1].to_string());
    }
    let ch_re =
        CH_RE.get_or_init(|| Regex::new(r#""channelId":"(UC[a-zA-Z0-9_-]{20,30})""#).unwrap());
    ch_re.captures(html).map(|c| c[1].to_string())
}

fn extract_live_chat_data(html: &str) -> Result<(Option<String>, String), String> {
    static RE1: OnceLock<Regex> = OnceLock::new();
    static RE2: OnceLock<Regex> = OnceLock::new();
    static KEY_RE: OnceLock<Regex> = OnceLock::new();

    let re1 = RE1.get_or_init(|| {
        Regex::new(r#"(?s)window\["ytInitialData"\]\s*=\s*(\{.+?\});\s*</script>"#).unwrap()
    });
    let re2 = RE2
        .get_or_init(|| Regex::new(r#"(?s)ytInitialData\s*=\s*(\{.+?\});\s*</script>"#).unwrap());

    let caps = re1
        .captures(html)
        .or_else(|| re2.captures(html))
        .ok_or_else(|| "No live chat found - is this a live stream?".to_string())?;

    let data: Value =
        serde_json::from_str(&caps[1]).map_err(|_| "Failed to parse ytInitialData".to_string())?;

    let renderer = data
        .pointer("/contents/liveChatRenderer")
        .or_else(|| {
            data.pointer("/contents/twoColumnWatchNextResults/conversationBar/liveChatRenderer")
        })
        .ok_or_else(|| "No live chat found - is this a live stream?".to_string())?;

    let cont = renderer.pointer("/continuations/0");
    let continuation = cont
        .and_then(|c| {
            c.pointer("/reloadContinuationData/continuation")
                .or_else(|| c.pointer("/timedContinuationData/continuation"))
                .or_else(|| c.pointer("/invalidationContinuationData/continuation"))
        })
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "Could not extract chat continuation token".to_string())?;

    let key_re = KEY_RE
        .get_or_init(|| Regex::new(r#""INNERTUBE_API_KEY":"([A-Za-z0-9_-]{10,128})""#).unwrap());
    let api_key = key_re
        .captures(html)
        .map(|c| c[1].to_string())
        .ok_or_else(|| {
            "Could not extract YouTube Innertube API key from live chat page".to_string()
        })?;

    Ok((Some(continuation), api_key))
}

fn parse_yt_action(action: &Value, emote_map: &HashMap<String, EmoteData>) -> Option<ChatMessage> {
    let item = action.pointer("/addChatItemAction/item")?;
    if let Some(msg) = item.get("liveChatTextMessageRenderer") {
        return parse_yt_message(msg, emote_map);
    }
    if let Some(paid) = item.get("liveChatPaidMessageRenderer") {
        return parse_yt_paid_message(paid, emote_map);
    }
    if let Some(sticker) = item.get("liveChatPaidStickerRenderer") {
        return parse_yt_paid_sticker(sticker);
    }
    if let Some(member) = item.get("liveChatMembershipItemRenderer") {
        return parse_yt_membership(member, emote_map);
    }
    None
}

fn extract_yt_runs(
    runs: Option<&Vec<Value>>,
    emote_map: &HashMap<String, EmoteData>,
) -> (String, Vec<MessageToken>) {
    let mut raw_text = String::new();
    let mut tokens = Vec::new();
    if let Some(runs) = runs {
        for run in runs {
            if let Some(t) = run.get("text").and_then(|t| t.as_str()) {
                raw_text.push_str(t);
                tokens.extend(tokenize_text_with_emotes(t, emote_map));
            } else if let Some(emoji) = run.get("emoji") {
                let label = emoji
                    .pointer("/shortcuts/0")
                    .or_else(|| emoji.pointer("/image/accessibility/accessibilityData/label"))
                    .and_then(|l| l.as_str())
                    .unwrap_or("")
                    .to_string();
                let url = emoji
                    .pointer("/image/thumbnails/0/url")
                    .and_then(|u| u.as_str())
                    .unwrap_or("")
                    .to_string();
                raw_text.push_str(&label);
                if is_allowed_emote_url(&url) {
                    tokens.push(MessageToken::Emote(EmoteData { name: label, url }));
                }
            }
        }
    }
    (raw_text, tokens)
}

fn extract_yt_plain_text(val: &Value) -> String {
    if let Some(simple) = val.get("simpleText").and_then(|s| s.as_str()) {
        return simple.to_string();
    }
    if let Some(runs) = val.get("runs").and_then(|r| r.as_array()) {
        let mut out = String::new();
        for run in runs {
            if let Some(t) = run.get("text").and_then(|t| t.as_str()) {
                out.push_str(t);
            }
        }
        return out;
    }
    String::new()
}

fn extract_yt_badges(item: &Value) -> (bool, bool) {
    let mut is_owner = false;
    let mut is_moderator = false;

    if let Some(arr) = item.get("authorBadges").and_then(|b| b.as_array()) {
        for b in arr {
            if let Some(tooltip) = b
                .pointer("/liveChatAuthorBadgeRenderer/tooltip")
                .and_then(|t| t.as_str())
            {
                if tooltip == "Owner" {
                    is_owner = true;
                } else if tooltip == "Moderator" {
                    is_moderator = true;
                }
            }
        }
    }

    (is_owner, is_moderator)
}

fn parse_yt_message(item: &Value, emote_map: &HashMap<String, EmoteData>) -> Option<ChatMessage> {
    let author_name = item
        .pointer("/authorName/simpleText")
        .and_then(|a| a.as_str())
        .unwrap_or("Unknown")
        .to_string();

    let (raw_text, tokens) = extract_yt_runs(
        item.pointer("/message/runs").and_then(|r| r.as_array()),
        emote_map,
    );
    let (is_owner, is_moderator) = extract_yt_badges(item);

    Some(ChatMessage {
        platform: Platform::YouTube,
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

fn parse_yt_paid_message(
    item: &Value,
    emote_map: &HashMap<String, EmoteData>,
) -> Option<ChatMessage> {
    let author_name = item
        .pointer("/authorName/simpleText")
        .and_then(|a| a.as_str())
        .unwrap_or("Unknown")
        .to_string();
    let amount = item
        .pointer("/purchaseAmountText/simpleText")
        .and_then(|a| a.as_str())
        .unwrap_or("")
        .trim();
    let donation_text = if amount.is_empty() {
        "Super Chat".to_string()
    } else {
        format!("Super Chat {amount}")
    };

    let (raw_text, tokens) = extract_yt_runs(
        item.pointer("/message/runs").and_then(|r| r.as_array()),
        emote_map,
    );
    let (is_owner, is_moderator) = extract_yt_badges(item);

    Some(ChatMessage {
        platform: Platform::YouTube,
        author_name: author_name.clone(),
        author_color: hash_color(&author_name),
        is_owner,
        is_moderator,
        tokens,
        raw_text,
        timestamp: ZonedDateTime::now(),
        is_donation: true,
        donation_text: Some(donation_text),
        reply_to: None,
    })
}

fn parse_yt_paid_sticker(item: &Value) -> Option<ChatMessage> {
    let author_name = item
        .pointer("/authorName/simpleText")
        .and_then(|a| a.as_str())
        .unwrap_or("Unknown")
        .to_string();
    let amount = item
        .pointer("/purchaseAmountText/simpleText")
        .and_then(|a| a.as_str())
        .unwrap_or("")
        .trim();
    let donation_text = if amount.is_empty() {
        "Super Sticker".to_string()
    } else {
        format!("Super Sticker {amount}")
    };
    let sticker_label = item
        .pointer("/sticker/accessibility/accessibilityData/label")
        .and_then(|l| l.as_str())
        .unwrap_or("")
        .to_string();
    let tokens = if sticker_label.is_empty() {
        Vec::new()
    } else {
        vec![MessageToken::Text(sticker_label.clone())]
    };
    let (is_owner, is_moderator) = extract_yt_badges(item);

    Some(ChatMessage {
        platform: Platform::YouTube,
        author_name: author_name.clone(),
        author_color: hash_color(&author_name),
        is_owner,
        is_moderator,
        tokens,
        raw_text: sticker_label,
        timestamp: ZonedDateTime::now(),
        is_donation: true,
        donation_text: Some(donation_text),
        reply_to: None,
    })
}

fn parse_yt_membership(
    item: &Value,
    emote_map: &HashMap<String, EmoteData>,
) -> Option<ChatMessage> {
    let author_name = item
        .pointer("/authorName/simpleText")
        .and_then(|a| a.as_str())
        .unwrap_or("Unknown")
        .to_string();

    let header = item
        .get("headerPrimaryText")
        .map(extract_yt_plain_text)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            item.get("headerSubtext")
                .map(extract_yt_plain_text)
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| "se ha hecho miembro".to_string());

    let (raw_text, tokens) = extract_yt_runs(
        item.pointer("/message/runs").and_then(|r| r.as_array()),
        emote_map,
    );
    let (is_owner, is_moderator) = extract_yt_badges(item);

    Some(ChatMessage {
        platform: Platform::YouTube,
        author_name: author_name.clone(),
        author_color: hash_color(&author_name),
        is_owner,
        is_moderator,
        tokens,
        raw_text,
        timestamp: ZonedDateTime::now(),
        is_donation: true,
        donation_text: Some(header),
        reply_to: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_youtube_text_message_with_emoji_and_badges() {
        let action = json!({
            "addChatItemAction": {
                "item": {
                    "liveChatTextMessageRenderer": {
                        "authorName": { "simpleText": "ChannelOwner" },
                        "authorBadges": [
                            { "liveChatAuthorBadgeRenderer": { "tooltip": "Owner" } }
                        ],
                        "message": {
                            "runs": [
                                { "text": "Hola " },
                                {
                                    "emoji": {
                                        "shortcuts": [":fire:"],
                                        "image": {
                                            "thumbnails": [{ "url": "https://yt3.ggpht.com/fire=w24-h24" }]
                                        }
                                    }
                                }
                            ]
                        }
                    }
                }
            }
        });

        let msg = parse_yt_action(&action, &HashMap::new()).expect("valid YT message");
        assert_eq!(msg.platform, Platform::YouTube);
        assert_eq!(msg.author_name, "ChannelOwner");
        assert!(msg.is_owner);
        assert!(!msg.is_donation);
        assert_eq!(msg.raw_text, "Hola :fire:");
        assert!(matches!(&msg.tokens[1], MessageToken::Emote(e) if e.name == ":fire:"));
    }

    #[test]
    fn parses_youtube_super_chat_sticker_and_membership() {
        let super_chat = json!({
            "addChatItemAction": {
                "item": {
                    "liveChatPaidMessageRenderer": {
                        "authorName": { "simpleText": "Donor" },
                        "purchaseAmountText": { "simpleText": "$10.00" },
                        "message": { "runs": [{ "text": "Grande!" }] }
                    }
                }
            }
        });
        let sc = parse_yt_action(&super_chat, &HashMap::new()).expect("super chat");
        assert!(sc.is_donation);
        assert_eq!(sc.donation_text.as_deref(), Some("Super Chat $10.00"));
        assert_eq!(sc.raw_text, "Grande!");

        let sticker = json!({
            "addChatItemAction": {
                "item": {
                    "liveChatPaidStickerRenderer": {
                        "authorName": { "simpleText": "StickerFan" },
                        "purchaseAmountText": { "simpleText": "€5.00" },
                        "sticker": { "accessibility": { "accessibilityData": { "label": "GG Pear" } } }
                    }
                }
            }
        });
        let st = parse_yt_action(&sticker, &HashMap::new()).expect("super sticker");
        assert!(st.is_donation);
        assert_eq!(st.donation_text.as_deref(), Some("Super Sticker €5.00"));
        assert_eq!(st.raw_text, "GG Pear");

        let member = json!({
            "addChatItemAction": {
                "item": {
                    "liveChatMembershipItemRenderer": {
                        "authorName": { "simpleText": "NewMember" },
                        "headerSubtext": { "runs": [{ "text": "Welcome to Tier 1!" }] }
                    }
                }
            }
        });
        let mb = parse_yt_action(&member, &HashMap::new()).expect("membership");
        assert!(mb.is_donation);
        assert_eq!(mb.donation_text.as_deref(), Some("Welcome to Tier 1!"));
    }

    #[test]
    fn extracts_live_chat_continuation_and_api_key() {
        let html = r#"
            <script>var ytInitialData = {"contents":{"liveChatRenderer":{"continuations":[{"reloadContinuationData":{"continuation":"CONT_TOKEN_123"}}]}}};</script>
            <script>ytcfg.set({"INNERTUBE_API_KEY":"AIzaSyTestKey123456"});</script>
        "#;
        let (cont, key) = extract_live_chat_data(html).expect("extracted");
        assert_eq!(cont.as_deref(), Some("CONT_TOKEN_123"));
        assert_eq!(key, "AIzaSyTestKey123456");
    }

    #[test]
    fn extracts_live_video_id_from_handle_page_html() {
        let canonical_html =
            r#"<link rel="canonical" href="https://www.youtube.com/watch?v=jfKfPfyJRdk">"#;
        assert_eq!(
            extract_live_video_id_from_html(canonical_html).as_deref(),
            Some("jfKfPfyJRdk")
        );

        let fallback_html =
            r#"{"currentVideoEndpoint":{"watchEndpoint":{"videoId":"dQw4w9WgXcQ"}}}"#;
        assert_eq!(
            extract_live_video_id_from_html(fallback_html).as_deref(),
            Some("dQw4w9WgXcQ")
        );

        assert!(extract_live_video_id_from_html("<html>no live stream</html>").is_none());
    }

    #[test]
    fn clamps_youtube_poll_timeout_bounds() {
        assert_eq!(clamp_yt_timeout_ms(Some(0)), MIN_YT_POLL_MS);
        assert_eq!(clamp_yt_timeout_ms(Some(250)), MIN_YT_POLL_MS);
        assert_eq!(clamp_yt_timeout_ms(Some(3500)), 3500);
        assert_eq!(clamp_yt_timeout_ms(Some(999_999)), MAX_YT_POLL_MS);
        assert_eq!(clamp_yt_timeout_ms(None), 5000);
    }

    #[test]
    fn extracts_youtube_channel_id_from_html() {
        let html_ext = r#"{"externalChannelId":"UC_x5XG1OV2P6uZZ5FSM9Ttw"}"#;
        assert_eq!(
            extract_youtube_channel_id(html_ext).as_deref(),
            Some("UC_x5XG1OV2P6uZZ5FSM9Ttw")
        );
        let html_fallback = r#"{"channelId":"UCSJ4gkVC6NrvII8umztf0Ow"}"#;
        assert_eq!(
            extract_youtube_channel_id(html_fallback).as_deref(),
            Some("UCSJ4gkVC6NrvII8umztf0Ow")
        );
        assert!(extract_youtube_channel_id(r#"{"channelId":"invalid"}"#).is_none());
    }
}
