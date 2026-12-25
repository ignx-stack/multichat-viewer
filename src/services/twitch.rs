use futures_util::{SinkExt, StreamExt};
use jiff::ZonedDateTime;
use std::collections::HashMap;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use uuid::Uuid;

use crate::emotes::{tokenize_message, EmoteStore};
use crate::services::{next_backoff, send_chat_message, sleep_or_cancel, INITIAL_RECONNECT_DELAY};
use crate::types::{AppEvent, ChatMessage, EmoteData, Platform, ReplyTo, StreamStatus};
use crate::utils::ensure_readable_color;

pub async fn run(
    channel: String,
    stream_id: String,
    tx: mpsc::Sender<AppEvent>,
    mut cancel_rx: watch::Receiver<bool>,
    ctx: egui::Context,
    emotes: EmoteStore,
) {
    let url = "wss://irc-ws.chat.twitch.tv:443";
    let channel_key = format!("twitch:{channel}");
    let mut backoff = INITIAL_RECONNECT_DELAY;
    let mut loaded_room_id: Option<String> = None;

    while !*cancel_rx.borrow() {
        let _ = tx.try_send(AppEvent::Status {
            stream_id: stream_id.clone(),
            status: StreamStatus::Connecting,
        });
        ctx.request_repaint();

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

        let nick = format!("justinfan{}", (Uuid::new_v4().as_u128() % 89999) + 10000);
        let init_cmds = [
            "CAP REQ :twitch.tv/tags twitch.tv/commands\r\n".to_string(),
            "PASS SCHMOOPIIE\r\n".to_string(),
            format!("NICK {nick}\r\n"),
            format!("JOIN #{channel}\r\n"),
        ];

        let mut init_failed = false;
        for cmd in init_cmds {
            if let Err(e) = write.send(Message::Text(cmd)).await {
                let _ = tx.try_send(AppEvent::Status {
                    stream_id: stream_id.clone(),
                    status: StreamStatus::Error(format!(
                        "Send error (reintentando en {}s): {e}",
                        backoff.as_secs()
                    )),
                });
                ctx.request_repaint();
                init_failed = true;
                break;
            }
        }
        if init_failed {
            if sleep_or_cancel(backoff, &mut cancel_rx).await {
                break;
            }
            backoff = next_backoff(backoff);
            continue;
        }

        backoff = INITIAL_RECONNECT_DELAY;
        let _ = tx.try_send(AppEvent::Status {
            stream_id: stream_id.clone(),
            status: StreamStatus::Connected,
        });
        ctx.request_repaint();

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
                            for line in text.split("\r\n") {
                                let line = line.trim();
                                if line.is_empty() { continue; }
                                if let Some(rest) = line.strip_prefix("PING") {
                                    let safe_rest: String = rest
                                        .chars()
                                        .filter(|&c| c != '\r' && c != '\n')
                                        .collect();
                                    let _ = write.send(Message::Text(format!("PONG{safe_rest}\r\n"))).await;
                                    continue;
                                }
                                let Some(parsed) = split_irc_line(line) else {
                                    continue;
                                };
                                if parsed.command == "ROOMSTATE" {
                                    if let Some(room_id) = extract_room_id(line) {
                                        if loaded_room_id.as_deref() != Some(room_id.as_str()) {
                                            loaded_room_id = Some(room_id.clone());
                                            let _ = tx.try_send(AppEvent::Metadata {
                                                stream_id: stream_id.clone(),
                                                channel_name: None,
                                                twitch_user_id: Some(room_id),
                                            });
                                        }
                                    }
                                    continue;
                                }
                                if parsed.command != "PRIVMSG" && parsed.command != "USERNOTICE" {
                                    continue;
                                }
                                let emote_map = emotes.get_emotes_for_channel(&channel_key).await;
                                if let Some(chat_msg) = parse_irc_line(line, &emote_map) {
                                    send_chat_message(&tx, chat_msg);
                                    ctx.request_repaint();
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

struct IrcLineParts<'a> {
    tags_raw: Option<&'a str>,
    prefix: Option<&'a str>,
    command: &'a str,
    rest: &'a str,
}

fn split_irc_line(line: &str) -> Option<IrcLineParts<'_>> {
    let (tags_raw, rest) = if let Some(stripped) = line.strip_prefix('@') {
        let (t, r) = stripped.split_once(' ')?;
        (Some(t), r)
    } else {
        (None, line)
    };

    let (prefix, rest) = if let Some(stripped) = rest.strip_prefix(':') {
        let (p, r) = stripped.split_once(' ')?;
        (Some(p), r)
    } else {
        (None, rest)
    };

    let (command, rest) = rest.split_once(' ').unwrap_or((rest, ""));
    Some(IrcLineParts {
        tags_raw,
        prefix,
        command,
        rest,
    })
}

fn extract_room_id(line: &str) -> Option<String> {
    let parsed = split_irc_line(line)?;
    if parsed.command != "ROOMSTATE" {
        return None;
    }
    let tags = parse_tags(parsed.tags_raw?);
    tags.get("room-id").filter(|s| !s.is_empty()).cloned()
}

fn parse_tags(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split(';') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), unescape_tag(v));
        }
    }
    map
}

fn unescape_tag(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('s') => out.push(' '),
                Some(':') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some('r') | Some('n') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_irc_line(line: &str, emote_map: &HashMap<String, EmoteData>) -> Option<ChatMessage> {
    let parsed = split_irc_line(line)?;
    let tags = parsed.tags_raw.map(parse_tags).unwrap_or_default();
    let prefix = parsed.prefix;
    let command = parsed.command;
    let rest = parsed.rest;
    let text = rest
        .split_once(" :")
        .map(|(_, m)| m.to_string())
        .unwrap_or_default();

    let is_donation;
    let donation_text;

    match command {
        "PRIVMSG" => {
            if let Some(bits) = tags.get("bits").filter(|b| !b.is_empty()) {
                is_donation = true;
                donation_text = Some(format!("ha enviado {bits} bits"));
            } else {
                is_donation = false;
                donation_text = None;
            }
        }
        "USERNOTICE" => {
            let msg_id = tags.get("msg-id").map(|s| s.as_str()).unwrap_or("");
            match msg_id {
                "sub" | "resub" => {
                    is_donation = true;
                    let months = tags
                        .get("msg-param-cumulative-months")
                        .map(|s| s.as_str())
                        .unwrap_or("1");
                    let plan = match tags
                        .get("msg-param-sub-plan")
                        .map(|s| s.as_str())
                        .unwrap_or("")
                    {
                        "Prime" => "Prime",
                        "1000" => "Tier 1",
                        "2000" => "Tier 2",
                        _ => "Tier 3",
                    };
                    donation_text = Some(if msg_id == "resub" {
                        format!("se ha resuscrito ({months} meses) con {plan}")
                    } else {
                        format!("se ha suscrito con {plan}")
                    });
                }
                "subgift" => {
                    is_donation = true;
                    let recipient = tags
                        .get("msg-param-recipient-display-name")
                        .or_else(|| tags.get("msg-param-recipient-user-name"))
                        .map(|s| s.as_str())
                        .unwrap_or("alguien");
                    let plan = match tags
                        .get("msg-param-sub-plan")
                        .map(|s| s.as_str())
                        .unwrap_or("")
                    {
                        "1000" => "Tier 1",
                        "2000" => "Tier 2",
                        _ => "Tier 3",
                    };
                    donation_text =
                        Some(format!("ha regalado una suscripcion {plan} a {recipient}"));
                }
                _ => return None,
            }
        }
        _ => return None,
    }

    let fallback_user = prefix
        .and_then(|p| p.split('!').next())
        .unwrap_or("Anonymous");
    let author_name = tags
        .get("display-name")
        .filter(|s| !s.is_empty())
        .map(|s| s.as_str())
        .unwrap_or(fallback_user)
        .to_string();

    let author_color = ensure_readable_color(tags.get("color").map(|s| s.as_str()), &author_name);

    let mut is_owner = false;
    let mut is_moderator = tags.get("mod").map(|v| v == "1").unwrap_or(false);

    if let Some(badge_str) = tags.get("badges").filter(|s| !s.is_empty()) {
        for b in badge_str.split(',') {
            if let Some((b_type, _)) = b.split_once('/') {
                if b_type == "broadcaster" {
                    is_owner = true;
                } else if b_type == "moderator" {
                    is_moderator = true;
                }
            }
        }
    }

    let tokens = tokenize_message(
        &text,
        Platform::Twitch,
        emote_map,
        tags.get("emotes").map(|s| s.as_str()),
    );

    let reply_to = match (
        tags.get("reply-parent-display-name")
            .filter(|s| !s.is_empty()),
        tags.get("reply-parent-msg-body").filter(|s| !s.is_empty()),
    ) {
        (Some(u), Some(t)) => Some(ReplyTo {
            user: u.clone(),
            text: t.clone(),
        }),
        _ => None,
    };

    Some(ChatMessage {
        platform: Platform::Twitch,
        author_name,
        author_color,
        is_owner,
        is_moderator,
        tokens,
        raw_text: text,
        timestamp: ZonedDateTime::now(),
        is_donation,
        donation_text,
        reply_to,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MessageToken;

    #[test]
    fn parses_privmsg_with_badges_reply_and_emotes() {
        let line = "@badges=broadcaster/1;color=#FF0000;display-name=Ibai;emotes=25:5-9;mod=0;reply-parent-display-name=Viewer;reply-parent-msg-body=hola\\smundo :ibai!ibai@ibai.tmi.twitch.tv PRIVMSG #ibai :hola Kappa";
        let msg = parse_irc_line(line, &HashMap::new()).expect("valid PRIVMSG");
        assert_eq!(msg.platform, Platform::Twitch);
        assert_eq!(msg.author_name, "Ibai");
        assert_eq!(msg.author_color, "#FF0000");
        assert!(msg.is_owner);
        assert!(!msg.is_moderator);
        assert!(!msg.is_donation);
        assert_eq!(msg.raw_text, "hola Kappa");
        assert!(matches!(&msg.tokens[1], MessageToken::Emote(e) if e.name == "Kappa"));
        let reply = msg.reply_to.expect("expected reply");
        assert_eq!(reply.user, "Viewer");
        assert_eq!(reply.text, "hola mundo");
    }

    #[test]
    fn parses_bits_and_usernotice_subscriptions() {
        let bits_line = "@bits=500;display-name=Supporter :sup!sup@sup.tmi.twitch.tv PRIVMSG #chan :Cheer500 vamos!";
        let bits_msg = parse_irc_line(bits_line, &HashMap::new()).expect("bits msg");
        assert!(bits_msg.is_donation);
        assert_eq!(
            bits_msg.donation_text.as_deref(),
            Some("ha enviado 500 bits")
        );

        let resub_line = "@display-name=SubUser;msg-id=resub;msg-param-cumulative-months=6;msg-param-sub-plan=Prime :tmi.twitch.tv USERNOTICE #chan :feliz directo";
        let resub_msg = parse_irc_line(resub_line, &HashMap::new()).expect("resub msg");
        assert!(resub_msg.is_donation);
        assert_eq!(
            resub_msg.donation_text.as_deref(),
            Some("se ha resuscrito (6 meses) con Prime")
        );

        let gift_line = "@display-name=Gifter;msg-id=subgift;msg-param-recipient-display-name=Lucky;msg-param-sub-plan=1000 :tmi.twitch.tv USERNOTICE #chan";
        let gift_msg = parse_irc_line(gift_line, &HashMap::new()).expect("gift msg");
        assert!(gift_msg.is_donation);
        assert_eq!(
            gift_msg.donation_text.as_deref(),
            Some("ha regalado una suscripcion Tier 1 a Lucky")
        );
    }

    #[test]
    fn extracts_room_id_from_roomstate() {
        let line = "@emote-only=0;room-id=12345678;slow=0 :tmi.twitch.tv ROOMSTATE #channel";
        assert_eq!(extract_room_id(line).as_deref(), Some("12345678"));

        let spoofed_privmsg =
            "@room-id=12345678;display-name=Troll :troll!t@t.tmi.twitch.tv PRIVMSG #channel :hello ROOMSTATE world";
        assert_eq!(extract_room_id(spoofed_privmsg), None);
        let msg = parse_irc_line(spoofed_privmsg, &HashMap::new()).expect("valid PRIVMSG");
        assert_eq!(msg.raw_text, "hello ROOMSTATE world");
    }

    #[test]
    fn unescapes_irc_tags_in_single_pass() {
        assert_eq!(unescape_tag(r"hola\smundo\:ok"), "hola mundo;ok");
        assert_eq!(unescape_tag(r"\\s\\n"), r"\s\n");
        assert_eq!(unescape_tag(r"line1\nline2\rline3"), "line1 line2 line3");
    }
}
