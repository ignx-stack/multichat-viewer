use chrono::Local;
use serde::Serialize;
use std::fs;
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

pub fn format_messages_txt(messages: &[ChatMessage]) -> String {
    let mut out = String::new();
    for msg in messages {
        let ts = msg.timestamp.format("%Y-%m-%d %H:%M:%S");
        let role = if msg.is_owner {
            " [HOST]"
        } else if msg.is_moderator {
            " [MOD]"
        } else {
            ""
        };
        let donation = msg
            .donation_text
            .as_deref()
            .map(|d| format!(" ({d})"))
            .unwrap_or_default();

        if msg.raw_text.is_empty() {
            out.push_str(&format!(
                "[{ts}] [{}]{role} {}{donation}\n",
                msg.platform.short_label(),
                msg.author_name
            ));
        } else {
            out.push_str(&format!(
                "[{ts}] [{}]{role} {}{donation}: {}\n",
                msg.platform.short_label(),
                msg.author_name,
                msg.raw_text
            ));
        }
    }
    out
}

pub fn format_messages_json(messages: &[ChatMessage]) -> Result<String, serde_json::Error> {
    let records: Vec<ExportRecord<'_>> = messages
        .iter()
        .map(|m| ExportRecord {
            timestamp: m.timestamp.to_rfc3339(),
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
    let filename = format!(
        "multichat-export-{}.{ext}",
        Local::now().format("%Y%m%d-%H%M%S")
    );
    let path = base_dir.join(filename);

    let content = match format {
        ExportFormat::Txt => format_messages_txt(messages),
        ExportFormat::Json => format_messages_json(messages).map_err(|e| e.to_string())?,
    };

    fs::write(&path, content).map_err(|e| e.to_string())?;
    Ok(path)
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
                timestamp: Local::now(),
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
                timestamp: Local::now(),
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
}
