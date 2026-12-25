use jiff::ZonedDateTime;
use serde::Serialize;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use crate::types::ChatMessage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Txt,
    Json,
}

#[derive(Debug, Serialize)]
struct ExportRecord<'a> {
    timestamp: String,
    platform: &'static str,
    author: &'a str,
    is_owner: bool,
    is_moderator: bool,
    is_donation: bool,
    donation_text: Option<&'a str>,
    message: &'a str,
}

fn sanitize_log_line(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c == '\r' || c == '\n' || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect()
}

pub fn format_messages_txt(messages: &[ChatMessage]) -> String {
    let mut out = String::new();
    for msg in messages {
        let ts = msg.timestamp.strftime("%Y-%m-%d %H:%M:%S");
        let role = if msg.is_owner {
            " [HOST]"
        } else if msg.is_moderator {
            " [MOD]"
        } else {
            ""
        };
        let author = sanitize_log_line(&msg.author_name);
        let donation = msg
            .donation_text
            .as_deref()
            .map(|d| format!(" ({})", sanitize_log_line(d)))
            .unwrap_or_default();

        if msg.raw_text.is_empty() {
            out.push_str(&format!(
                "[{ts}] [{}]{role} {author}{donation}\n",
                msg.platform.short_label(),
            ));
        } else {
            let text = sanitize_log_line(&msg.raw_text);
            out.push_str(&format!(
                "[{ts}] [{}]{role} {author}{donation}: {text}\n",
                msg.platform.short_label(),
            ));
        }
    }
    out
}

pub fn format_messages_json(messages: &[ChatMessage]) -> Result<String, serde_json::Error> {
    let records: Vec<ExportRecord<'_>> = messages
        .iter()
        .map(|m| ExportRecord {
            timestamp: m.timestamp.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
            platform: m.platform.as_str(),
            author: &m.author_name,
            is_owner: m.is_owner,
            is_moderator: m.is_moderator,
            is_donation: m.is_donation,
            donation_text: m.donation_text.as_deref(),
            message: &m.raw_text,
        })
        .collect();
    serde_json::to_string_pretty(&records)
}

pub fn export_messages(messages: &[ChatMessage], format: ExportFormat) -> Result<PathBuf, String> {
    let base_dir = dirs::download_dir()
        .or_else(dirs::document_dir)
        .or_else(dirs::config_dir)
        .ok_or_else(|| "Could not determine export directory".to_string())?;

    let ext = match format {
        ExportFormat::Txt => "txt",
        ExportFormat::Json => "json",
    };
    let stamp = ZonedDateTime::now().strftime("%Y%m%d-%H%M%S");
    let content = match format {
        ExportFormat::Txt => format_messages_txt(messages),
        ExportFormat::Json => format_messages_json(messages).map_err(|e| e.to_string())?,
    };

    for suffix in 0..100u32 {
        let filename = if suffix == 0 {
            format!("multichat-export-{stamp}.{ext}")
        } else {
            format!("multichat-export-{stamp}-{suffix}.{ext}")
        };
        let path = base_dir.join(filename);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(content.as_bytes())
                    .map_err(|e| e.to_string())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }

    Err("Could not create a unique export file".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Platform;

    fn sample_messages() -> Vec<ChatMessage> {
        vec![
            ChatMessage {
                platform: Platform::Twitch,
                author_name: "Alice".into(),
                author_color: "#9146FF".into(),
                is_owner: false,
                is_moderator: true,
                tokens: Vec::new(),
                raw_text: "hello chat".into(),
                timestamp: ZonedDateTime::now(),
                is_donation: false,
                donation_text: None,
                reply_to: None,
            },
            ChatMessage {
                platform: Platform::YouTube,
                author_name: "Bob".into(),
                author_color: "#FF0000".into(),
                is_owner: false,
                is_moderator: false,
                tokens: Vec::new(),
                raw_text: "great stream".into(),
                timestamp: ZonedDateTime::now(),
                is_donation: true,
                donation_text: Some("Super Chat $5.00".into()),
                reply_to: None,
            },
        ]
    }

    #[test]
    fn formats_txt_export_with_roles_and_donations() {
        let txt = format_messages_txt(&sample_messages());
        assert!(txt.contains("[TW] [MOD] Alice: hello chat"));
        assert!(txt.contains("[YT] Bob (Super Chat $5.00): great stream"));
    }

    #[test]
    fn formats_valid_json_export() {
        let json_str = format_messages_json(&sample_messages()).expect("json");
        let parsed: serde_json::Value = serde_json::from_str(&json_str).expect("valid json");
        let arr = parsed.as_array().expect("json array");
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["platform"], "twitch");
        assert_eq!(arr[0]["is_moderator"], true);
        assert_eq!(arr[1]["is_donation"], true);
        assert_eq!(arr[1]["donation_text"], "Super Chat $5.00");
    }

    #[test]
    fn sanitizes_newlines_in_txt_export_to_prevent_log_forging() {
        let msgs = vec![ChatMessage {
            platform: Platform::Twitch,
            author_name: "Evil\nUser".into(),
            author_color: "#FF0000".into(),
            is_owner: false,
            is_moderator: false,
            tokens: Vec::new(),
            raw_text: "hello\n[2026-01-01 00:00:00] [TW] [HOST] Fake: spoofed".into(),
            timestamp: ZonedDateTime::now(),
            is_donation: false,
            donation_text: None,
            reply_to: None,
        }];
        let txt = format_messages_txt(&msgs);
        assert_eq!(txt.lines().count(), 1);
    }
}
