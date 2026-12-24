use crate::types::Platform;
use egui::Color32;
use regex::Regex;
use std::sync::OnceLock;

const CHAT_COLORS: &[&str] = &[
    "#FF0000", "#0000FF", "#008000", "#B22222", "#FF7F50", "#9ACD32", "#FF4500", "#2E8B57",
    "#DAA520", "#D2691E", "#5F9EA0", "#1E90FF", "#FF69B4", "#8A2BE2", "#00FF7F",
];

pub fn hash_color(name: &str) -> String {
    let mut hash: i32 = 0;
    for b in name.bytes() {
        hash = (b as i32).wrapping_add(hash.wrapping_shl(5).wrapping_sub(hash));
    }
    let idx = (hash.unsigned_abs() as usize) % CHAT_COLORS.len();
    CHAT_COLORS[idx].to_string()
}

pub fn normalize_hex_color(color: &str) -> Option<String> {
    let trimmed = color.trim().trim_start_matches('#');
    if trimmed.len() == 6 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{}", trimmed.to_ascii_uppercase()))
    } else {
        None
    }
}

pub fn ensure_readable_color(color: Option<&str>, fallback_name: &str) -> String {
    match color.and_then(normalize_hex_color) {
        Some(valid_hex) => valid_hex,
        None => hash_color(fallback_name),
    }
}

pub fn platform_color(platform: Platform) -> Color32 {
    match platform {
        Platform::Twitch => Color32::from_rgb(0x91, 0x46, 0xFF),
        Platform::YouTube => Color32::from_rgb(0xFF, 0x00, 0x00),
        Platform::Kick => Color32::from_rgb(0x53, 0xFC, 0x18),
    }
}

pub fn parse_hex_color(hex: &str) -> Color32 {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    Color32::from_rgb(0x60, 0xA5, 0xFA)
}

#[derive(Debug, Clone)]
pub struct ParsedStream {
    pub platform: Platform,
    pub channel: String,
}

pub fn parse_stream_url(input: &str) -> Option<ParsedStream> {
    if let Some(ch) = extract_twitch_url(input) {
        return Some(ParsedStream {
            platform: Platform::Twitch,
            channel: ch,
        });
    }
    if let Some(vid) = extract_youtube_url(input) {
        return Some(ParsedStream {
            platform: Platform::YouTube,
            channel: vid,
        });
    }
    if let Some(ch) = extract_kick_channel(input) {
        return Some(ParsedStream {
            platform: Platform::Kick,
            channel: ch,
        });
    }
    if let Some(ch) = extract_twitch_plain(input) {
        return Some(ParsedStream {
            platform: Platform::Twitch,
            channel: ch,
        });
    }
    if let Some(vid) = extract_youtube_plain(input) {
        return Some(ParsedStream {
            platform: Platform::YouTube,
            channel: vid,
        });
    }
    None
}

fn extract_twitch_plain(input: &str) -> Option<String> {
    static PLAIN_RE: OnceLock<Regex> = OnceLock::new();
    let trimmed = input.trim();
    let plain_re = PLAIN_RE.get_or_init(|| Regex::new(r"^#?([a-zA-Z0-9_]{3,25})$").unwrap());
    let caps = plain_re.captures(trimmed)?;
    Some(caps[1].to_lowercase())
}

fn extract_twitch_url(input: &str) -> Option<String> {
    static URL_RE: OnceLock<Regex> = OnceLock::new();

    let trimmed = input.trim();
    let url_re = URL_RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:https?://)?(?:www\.|m\.)?twitch\.tv/(?:popout/|moderator/)?([a-z0-9_]{3,25})(?:/|$|\?)").unwrap()
    });
    let caps = url_re.captures(trimmed)?;
    let candidate = caps[1].to_lowercase();
    let reserved = [
        "directory",
        "p",
        "downloads",
        "jobs",
        "turbo",
        "settings",
        "subscriptions",
        "inventory",
        "drops",
        "wallet",
        "videos",
    ];
    if reserved.contains(&candidate.as_str()) {
        return None;
    }
    Some(candidate)
}

fn extract_youtube_plain(input: &str) -> Option<String> {
    static PLAIN_RE: OnceLock<Regex> = OnceLock::new();
    let trimmed = input.trim();
    let plain_re = PLAIN_RE.get_or_init(|| Regex::new(r"^[a-zA-Z0-9_-]{11}$").unwrap());
    if plain_re.is_match(trimmed) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn extract_youtube_url(input: &str) -> Option<String> {
    static URL_RE: OnceLock<Regex> = OnceLock::new();
    static HANDLE_RE: OnceLock<Regex> = OnceLock::new();

    let trimmed = input.trim();
    let url_re = URL_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:https?://)?(?:www\.|m\.)?(?:youtube\.com/(?:watch\?(?:[^#\s]*&)?v=|embed/|v/|live/|shorts/)|youtu\.be/)([a-zA-Z0-9_-]{11})(?:[/?&#]|$)",
        )
        .unwrap()
    });
    if let Some(caps) = url_re.captures(trimmed) {
        return Some(caps[1].to_string());
    }
    let handle_re = HANDLE_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:https?://)?(?:www\.|m\.)?youtube\.com/(@[a-zA-Z0-9._-]{2,64})(?:/live)?(?:/|$|\?)",
        )
        .unwrap()
    });
    let caps = handle_re.captures(trimmed)?;
    Some(caps[1].to_string())
}

fn extract_kick_channel(input: &str) -> Option<String> {
    static URL_RE: OnceLock<Regex> = OnceLock::new();

    let trimmed = input.trim();
    let url_re = URL_RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:https?://)?(?:www\.)?kick\.com/([a-zA-Z0-9_-]{1,64})(?:/|$|\?)")
            .unwrap()
    });
    let caps = url_re.captures(trimmed)?;
    Some(caps[1].to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_stream_urls() {
        let tw = parse_stream_url("https://www.twitch.tv/ibai").unwrap();
        assert_eq!(tw.platform, Platform::Twitch);
        assert_eq!(tw.channel, "ibai");

        let tw_plain = parse_stream_url("xqc").unwrap();
        assert_eq!(tw_plain.platform, Platform::Twitch);
        assert_eq!(tw_plain.channel, "xqc");

        let yt = parse_stream_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert_eq!(yt.platform, Platform::YouTube);
        assert_eq!(yt.channel, "dQw4w9WgXcQ");

        let yt_live = parse_stream_url("https://youtu.be/dQw4w9WgXcQ").unwrap();
        assert_eq!(yt_live.platform, Platform::YouTube);
        assert_eq!(yt_live.channel, "dQw4w9WgXcQ");

        let yt_handle = parse_stream_url("https://www.youtube.com/@LofiGirl/live").unwrap();
        assert_eq!(yt_handle.platform, Platform::YouTube);
        assert_eq!(yt_handle.channel, "@LofiGirl");

        let yt_handle_root = parse_stream_url("https://youtube.com/@SomeCreator").unwrap();
        assert_eq!(yt_handle_root.platform, Platform::YouTube);
        assert_eq!(yt_handle_root.channel, "@SomeCreator");

        let kick = parse_stream_url("https://kick.com/xqc").unwrap();
        assert_eq!(kick.platform, Platform::Kick);
        assert_eq!(kick.channel, "xqc");

        assert!(parse_stream_url("https://twitch.tv/directory").is_none());
        assert!(parse_stream_url("not a valid url!").is_none());
    }

    #[test]
    fn parses_hex_colors_safely() {
        assert_eq!(
            parse_hex_color("#9146FF"),
            Color32::from_rgb(0x91, 0x46, 0xFF)
        );
        assert_eq!(
            parse_hex_color("invalid"),
            Color32::from_rgb(0x60, 0xA5, 0xFA)
        );
        assert_eq!(
            ensure_readable_color(Some("transparent"), "Alice"),
            hash_color("Alice")
        );
        assert_eq!(ensure_readable_color(Some(" #aabbcc "), "Alice"), "#AABBCC");
        assert!(parse_stream_url("https://evil.example/?q=youtu.be/dQw4w9WgXcQ").is_none());
    }
}
