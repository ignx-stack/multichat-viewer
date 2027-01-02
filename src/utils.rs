use crate::types::Platform;
use egui::Color32;
use regex::Regex;
use std::sync::OnceLock;

const CHAT_COLORS: &[&str] = &[
    "#F87171", "#60A5FA", "#4ADE80", "#FB7185", "#FB923C", "#A3E635", "#F97316", "#34D399",
    "#FACC15", "#F59E0B", "#38BDF8", "#818CF8", "#F472B6", "#C084FC", "#2DD4BF",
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
        Platform::YouTube => Color32::from_rgb(0xEF, 0x44, 0x44),
        Platform::Kick => Color32::from_rgb(0x53, 0xFC, 0x18),
        Platform::TikTok => Color32::from_rgb(0xFE, 0x2C, 0x55),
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

/// Parses an author hex color and adjusts luminance for readability against
/// either dark or light backgrounds.
pub fn readable_author_color_for_bg(hex: &str, light_bg: bool) -> Color32 {
    let c = parse_hex_color(hex);
    let luma = 0.2126 * (c.r() as f32) + 0.7152 * (c.g() as f32) + 0.0722 * (c.b() as f32);
    if light_bg {
        const MAX_LUMA: f32 = 122.0;
        if luma <= MAX_LUMA {
            return c;
        }
        // Darken overly bright author colors (e.g. neon green, yellow) on light surfaces
        // while preserving hue saturation.
        let scale = (MAX_LUMA / luma).clamp(0.32, 1.0);
        let darken = |ch: u8| -> u8 { (ch as f32 * scale).round().clamp(0.0, 255.0) as u8 };
        Color32::from_rgb(darken(c.r()), darken(c.g()), darken(c.b()))
    } else {
        const MIN_LUMA: f32 = 128.0;
        if luma >= MIN_LUMA {
            return c;
        }
        let blend = ((MIN_LUMA - luma) / (255.0 - luma)).clamp(0.0, 0.72);
        let lift = |ch: u8| -> u8 { (ch as f32 + (255.0 - ch as f32) * blend).round() as u8 };
        Color32::from_rgb(lift(c.r()), lift(c.g()), lift(c.b()))
    }
}

/// Parses an author hex color and lifts overly dark tones for dark-background readability.
#[allow(dead_code)]
pub fn readable_author_color(hex: &str) -> Color32 {
    readable_author_color_for_bg(hex, false)
}

const MAX_PASTE_BYTES: usize = 2 * 1024 * 1024;

/// Extracts a Kick `chatroom_id` from either a numeric string or pasted JSON
/// copied from `https://kick.com/api/v2/channels/<slug>`.
pub fn extract_kick_chatroom_from_paste(input: &str) -> Option<u64> {
    if input.len() > MAX_PASTE_BYTES {
        return None;
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(id) = trimmed.parse::<u64>() {
        return (id > 0).then_some(id);
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(id) = val
            .pointer("/chatroom/id")
            .and_then(|v| v.as_u64())
            .or_else(|| val.get("chatroom_id").and_then(|v| v.as_u64()))
        {
            if id > 0 {
                return Some(id);
            }
        }
    }
    static JSON_CHATROOM_RE: OnceLock<Regex> = OnceLock::new();
    let json_re = JSON_CHATROOM_RE
        .get_or_init(|| Regex::new(r#""chatroom"\s*:\s*\{[^{}]*"id"\s*:\s*(\d{1,12})"#).unwrap());
    if let Some(caps) = json_re.captures(trimmed) {
        if let Ok(id) = caps[1].parse::<u64>() {
            if id > 0 {
                return Some(id);
            }
        }
    }
    // Firefox / browser JSON viewer tree copy (keys without quotes/braces, e.g. "chatroom\nid\t12345")
    static TREE_CHATROOM_RE: OnceLock<Regex> = OnceLock::new();
    let tree_re = TREE_CHATROOM_RE.get_or_init(|| {
        Regex::new(r"(?im)(?:^|\s)chatroom\s*[:\{\r\n]\s*id[\s:]+(\d{1,12})\b").unwrap()
    });
    if let Some(caps) = tree_re.captures(trimmed) {
        if let Ok(id) = caps[1].parse::<u64>() {
            if id > 0 {
                return Some(id);
            }
        }
    }
    static FLAT_CHATROOM_RE: OnceLock<Regex> = OnceLock::new();
    let flat_re = FLAT_CHATROOM_RE
        .get_or_init(|| Regex::new(r#"(?i)"?chatroom_id"?[\s:]+(\d{1,12})\b"#).unwrap());
    let caps = flat_re.captures(trimmed)?;
    let id = caps[1].parse::<u64>().ok()?;
    (id > 0).then_some(id)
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
    if let Some(ch) = extract_tiktok_channel(input) {
        return Some(ParsedStream {
            platform: Platform::TikTok,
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
        Regex::new(
            r"(?i)^(?:https?://)?(?:www\.)?kick\.com/([a-zA-Z0-9_-]{1,64})(?:/?(?:#(\d{1,12})|\?(?:[^#\s]*&)?chatroom=(\d{1,12})(?:&[^#\s]*)?)|/|$|\?)",
        )
        .unwrap()
    });
    let caps = url_re.captures(trimmed)?;
    let slug = caps[1].to_lowercase();
    if let Some(chatroom) = caps.get(2).or_else(|| caps.get(3)) {
        Some(format!("{slug}#{}", chatroom.as_str()))
    } else {
        Some(slug)
    }
}

fn extract_tiktok_channel(input: &str) -> Option<String> {
    static URL_RE: OnceLock<Regex> = OnceLock::new();

    let trimmed = input.trim();
    let url_re = URL_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:https?://)?(?:www\.|m\.)?tiktok\.com/@([a-zA-Z0-9._]{2,32})(?:/live)?(?:/|$|\?)",
        )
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

        let kick_hash = parse_stream_url("https://kick.com/kodd#4918022").unwrap();
        assert_eq!(kick_hash.platform, Platform::Kick);
        assert_eq!(kick_hash.channel, "kodd#4918022");

        let kick_query = parse_stream_url("https://kick.com/kodd?chatroom=4918022").unwrap();
        assert_eq!(kick_query.platform, Platform::Kick);
        assert_eq!(kick_query.channel, "kodd#4918022");

        let tt = parse_stream_url("https://www.tiktok.com/@streamer_es/live").unwrap();
        assert_eq!(tt.platform, Platform::TikTok);
        assert_eq!(tt.channel, "streamer_es");

        let tt_root = parse_stream_url("tiktok.com/@User.Name").unwrap();
        assert_eq!(tt_root.platform, Platform::TikTok);
        assert_eq!(tt_root.channel, "user.name");

        assert!(parse_stream_url("https://twitch.tv/directory").is_none());
        assert!(parse_stream_url("not a valid url!").is_none());
    }

    #[test]
    fn readable_author_color_adapts_to_light_and_dark_backgrounds() {
        // Dark blue lifted on dark backgrounds
        let on_dark = readable_author_color_for_bg("#111144", false);
        let dark_luma =
            0.2126 * on_dark.r() as f32 + 0.7152 * on_dark.g() as f32 + 0.0722 * on_dark.b() as f32;
        assert!(dark_luma >= 120.0);

        // Bright yellow / Kick neon green darkened on light backgrounds (e.g. Frutiger Aero)
        for bright in ["#FACC15", "#53FC18", "#FFFFFF"] {
            let on_light = readable_author_color_for_bg(bright, true);
            let light_luma = 0.2126 * on_light.r() as f32
                + 0.7152 * on_light.g() as f32
                + 0.0722 * on_light.b() as f32;
            assert!(
                light_luma <= 126.0,
                "expected {bright} darkened on light bg, got luma {light_luma}"
            );
        }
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
        let lifted = readable_author_color("#0000FF");
        let luma =
            0.2126 * lifted.r() as f32 + 0.7152 * lifted.g() as f32 + 0.0722 * lifted.b() as f32;
        assert!(luma >= 125.0, "expected readable luma, got {luma}");
        assert!(parse_stream_url("https://evil.example/?q=youtu.be/dQw4w9WgXcQ").is_none());
    }

    #[test]
    fn extracts_kick_chatroom_id_from_paste() {
        assert_eq!(extract_kick_chatroom_from_paste("4918022"), Some(4918022));
        assert_eq!(
            extract_kick_chatroom_from_paste(
                r#"{"id":4937119,"slug":"kodd","chatroom":{"id":4918022,"chatable_id":4937119}}"#
            ),
            Some(4918022)
        );
        assert_eq!(
            extract_kick_chatroom_from_paste(r#"partial "chatroom": { "id": 12345 }"#),
            Some(12345)
        );
        assert_eq!(
            extract_kick_chatroom_from_paste(
                "livestream\nid 145797049\nchannel_id 1888230\nchatroom\nid 1862583\nchatable_type \"App\\\\Models\\\\Channel\""
            ),
            Some(1862583)
        );
        assert_eq!(
            extract_kick_chatroom_from_paste("chatroom_id\t4918022"),
            Some(4918022)
        );
        assert_eq!(extract_kick_chatroom_from_paste("0"), None);
        assert_eq!(extract_kick_chatroom_from_paste("no id here"), None);
    }
}
