use crate::types::{AppEvent, EmoteData, EmoteFrame, MessageToken, Platform};
use egui::ColorImage;
use image::{AnimationDecoder, ImageDecoder, ImageFormat, Limits};
use regex::Regex;
use reqwest::redirect::Policy;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::{mpsc, RwLock, Semaphore};

const MAX_EMOTE_BYTES: usize = 2 * 1024 * 1024; // 2 MiB
const MAX_API_JSON_BYTES: usize = 4 * 1024 * 1024; // 4 MiB
const MAX_EMOTE_DIMENSION: u32 = 512;
const MAX_EMOTE_DECODE_ALLOC: u64 = 8 * 1024 * 1024; // 8 MiB
const MAX_ANIM_FRAMES: usize = 48;
const MAX_ANIM_TOTAL_BYTES: usize = 12 * 1024 * 1024; // 12 MiB decoded RGBA across frames
const MAX_EMOTES_PER_MESSAGE: usize = 24;
const MAX_CONCURRENT_EMOTE_DOWNLOADS: usize = 12;
const MIN_FRAME_DELAY_MS: u32 = 30;
const MAX_FRAME_DELAY_MS: u32 = 2000;

pub const ALLOWED_EMOTE_HOSTS: &[&str] = &[
    "cdn.7tv.app",
    "7tv.app",
    "cdn.betterttv.net",
    "cdn.frankerfacez.com",
    "static-cdn.jtvnw.net",
    "files.kick.com",
    "yt3.ggpht.com",
    "lh3.googleusercontent.com",
    "www.gstatic.com",
    "fonts.gstatic.com",
    "i.ytimg.com",
];

fn is_allowed_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    ALLOWED_EMOTE_HOSTS
        .iter()
        .any(|allowed| lower == *allowed || lower.ends_with(&format!(".{allowed}")))
}

pub fn is_allowed_emote_url(raw: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    if parsed.port().is_some() {
        return false;
    }
    match parsed.host_str() {
        Some(host) => is_allowed_host(host),
        None => false,
    }
}

fn is_safe_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn api_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .redirect(Policy::limited(3))
            .build()
            .expect("Failed to build API HTTP client")
    })
}

fn emote_cdn_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .redirect(Policy::custom(|attempt| {
                if attempt.previous().len() >= 3 {
                    return attempt.stop();
                }
                if is_allowed_emote_url(attempt.url().as_str()) {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .build()
            .expect("Failed to build emote CDN HTTP client")
    })
}

fn emote_download_semaphore() -> &'static Semaphore {
    static SEM: OnceLock<Semaphore> = OnceLock::new();
    SEM.get_or_init(|| Semaphore::new(MAX_CONCURRENT_EMOTE_DOWNLOADS))
}

pub async fn read_response_bytes_limited(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    if !resp.status().is_success() {
        return None;
    }
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return None;
        }
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if bytes.len().saturating_add(chunk.len()) > max_bytes {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

async fn fetch_json_limited(client: &reqwest::Client, url: &str) -> Option<Value> {
    let resp = client.get(url).send().await.ok()?;
    let bytes = read_response_bytes_limited(resp, MAX_API_JSON_BYTES).await?;
    serde_json::from_slice(&bytes).ok()
}

#[derive(Clone, Default)]
pub struct EmoteStore {
    inner: Arc<RwLock<EmoteStoreInner>>,
}

#[derive(Default)]
struct EmoteStoreInner {
    global: Arc<HashMap<String, EmoteData>>,
    channels: HashMap<String, HashMap<String, EmoteData>>,
    merged_cache: HashMap<String, Arc<HashMap<String, EmoteData>>>,
}

impl EmoteStoreInner {
    fn rebuild_merged(&mut self, channel_key: &str) -> Arc<HashMap<String, EmoteData>> {
        let mut merged = (*self.global).clone();
        if let Some(ch) = self.channels.get(channel_key) {
            for (k, v) in ch {
                merged.insert(k.clone(), v.clone());
            }
        }
        let arc = Arc::new(merged);
        self.merged_cache
            .insert(channel_key.to_string(), arc.clone());
        arc
    }
}

impl EmoteStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn load_global_emotes(&self) {
        let client = api_client();
        let mut map = HashMap::new();

        // 7TV global
        if let Some(data) = fetch_json_limited(client, "https://7tv.io/v3/emote-sets/global").await
        {
            if let Some(emotes) = data.get("emotes").and_then(|e| e.as_array()) {
                for emote in emotes {
                    add_7tv_emote(emote, &mut map);
                }
            }
        }

        // BTTV global
        if let Some(data) =
            fetch_json_limited(client, "https://api.betterttv.net/3/cached/emotes/global").await
        {
            if let Some(emotes) = data.as_array() {
                for emote in emotes {
                    add_bttv_emote(emote, &mut map);
                }
            }
        }

        // FFZ global
        if let Some(data) =
            fetch_json_limited(client, "https://api.frankerfacez.com/v1/set/global").await
        {
            if let Some(sets) = data.get("sets").and_then(|s| s.as_object()) {
                for set in sets.values() {
                    if let Some(emotes) = set.get("emoticons").and_then(|e| e.as_array()) {
                        for emote in emotes {
                            add_ffz_emote(emote, &mut map);
                        }
                    }
                }
            }
        }

        let mut inner = self.inner.write().await;
        inner.global = Arc::new(map);
        inner.merged_cache.clear();
    }

    pub async fn load_twitch_channel_emotes(&self, twitch_user_id: &str, channel_name: &str) {
        if twitch_user_id.is_empty()
            || twitch_user_id.len() > 32
            || !twitch_user_id.bytes().all(|b| b.is_ascii_digit())
        {
            return;
        }
        if channel_name.is_empty()
            || channel_name.len() > 50
            || !channel_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return;
        }

        let client = api_client();
        let mut map = HashMap::new();

        // 7TV channel
        if let Some(data) = fetch_json_limited(
            client,
            &format!("https://7tv.io/v3/users/twitch/{twitch_user_id}"),
        )
        .await
        {
            if let Some(emotes) = data.pointer("/emote_set/emotes").and_then(|e| e.as_array()) {
                for emote in emotes {
                    add_7tv_emote(emote, &mut map);
                }
            }
        }

        // BTTV channel
        if let Some(data) = fetch_json_limited(
            client,
            &format!("https://api.betterttv.net/3/cached/users/twitch/{twitch_user_id}"),
        )
        .await
        {
            for key in ["channelEmotes", "sharedEmotes"] {
                if let Some(emotes) = data.get(key).and_then(|e| e.as_array()) {
                    for emote in emotes {
                        add_bttv_emote(emote, &mut map);
                    }
                }
            }
        }

        // FFZ channel
        if let Some(data) = fetch_json_limited(
            client,
            &format!("https://api.frankerfacez.com/v1/room/{channel_name}"),
        )
        .await
        {
            if let Some(sets) = data.get("sets").and_then(|s| s.as_object()) {
                for set in sets.values() {
                    if let Some(emotes) = set.get("emoticons").and_then(|e| e.as_array()) {
                        for emote in emotes {
                            add_ffz_emote(emote, &mut map);
                        }
                    }
                }
            }
        }

        let key = format!("twitch:{channel_name}");
        let mut inner = self.inner.write().await;
        inner.channels.insert(key.clone(), map);
        inner.rebuild_merged(&key);
    }

    pub async fn load_kick_channel_emotes(&self, kick_user_id: &str, channel_slug: &str) {
        if kick_user_id.is_empty()
            || kick_user_id.len() > 32
            || !kick_user_id.bytes().all(|b| b.is_ascii_digit())
        {
            return;
        }
        if channel_slug.is_empty()
            || channel_slug.len() > 64
            || !channel_slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return;
        }

        let client = api_client();
        let mut map = HashMap::new();

        if let Some(data) = fetch_json_limited(
            client,
            &format!("https://7tv.io/v3/users/kick/{kick_user_id}"),
        )
        .await
        {
            if let Some(emotes) = data.pointer("/emote_set/emotes").and_then(|e| e.as_array()) {
                for emote in emotes {
                    add_7tv_emote(emote, &mut map);
                }
            }
        }

        if !map.is_empty() {
            let key = format!("kick:{channel_slug}");
            let mut inner = self.inner.write().await;
            inner.channels.insert(key.clone(), map);
            inner.rebuild_merged(&key);
        }
    }

    pub async fn load_youtube_channel_emotes(&self, youtube_channel_id: &str, video_id: &str) {
        if youtube_channel_id.len() < 12
            || youtube_channel_id.len() > 64
            || !youtube_channel_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return;
        }
        if video_id.is_empty()
            || video_id.len() > 64
            || !video_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return;
        }

        let client = api_client();
        let mut map = HashMap::new();

        // 7TV YouTube channel emotes
        if let Some(data) = fetch_json_limited(
            client,
            &format!("https://7tv.io/v3/users/youtube/{youtube_channel_id}"),
        )
        .await
        {
            if let Some(emotes) = data.pointer("/emote_set/emotes").and_then(|e| e.as_array()) {
                for emote in emotes {
                    add_7tv_emote(emote, &mut map);
                }
            }
        }

        // BTTV YouTube channel emotes
        if let Some(data) = fetch_json_limited(
            client,
            &format!("https://api.betterttv.net/3/cached/users/youtube/{youtube_channel_id}"),
        )
        .await
        {
            for key in ["channelEmotes", "sharedEmotes"] {
                if let Some(emotes) = data.get(key).and_then(|e| e.as_array()) {
                    for emote in emotes {
                        add_bttv_emote(emote, &mut map);
                    }
                }
            }
        }

        if !map.is_empty() {
            let key = format!("youtube:{video_id}");
            let mut inner = self.inner.write().await;
            inner.channels.insert(key.clone(), map);
            inner.rebuild_merged(&key);
        }
    }

    pub async fn get_emotes_for_channel(
        &self,
        channel_key: &str,
    ) -> Arc<HashMap<String, EmoteData>> {
        {
            let inner = self.inner.read().await;
            if let Some(cached) = inner.merged_cache.get(channel_key) {
                return cached.clone();
            }
            if !inner.channels.contains_key(channel_key) {
                return inner.global.clone();
            }
        }
        let mut inner = self.inner.write().await;
        inner.rebuild_merged(channel_key)
    }
}

fn add_7tv_emote(emote: &Value, map: &mut HashMap<String, EmoteData>) {
    let name = match emote.get("name").and_then(|n| n.as_str()) {
        Some(n) if !n.is_empty() => n,
        _ => return,
    };
    let host_url = match emote.pointer("/data/host/url").and_then(|u| u.as_str()) {
        Some(u) => u,
        None => return,
    };
    let base_url = if host_url.starts_with("//") {
        format!("https:{host_url}")
    } else {
        host_url.to_string()
    };
    let full_url = format!("{base_url}/1x.webp");
    if !is_allowed_emote_url(&full_url) {
        return;
    }
    map.insert(
        name.to_string(),
        EmoteData {
            name: name.to_string(),
            url: full_url,
        },
    );
}

fn add_bttv_emote(emote: &Value, map: &mut HashMap<String, EmoteData>) {
    let code = match emote.get("code").and_then(|c| c.as_str()) {
        Some(c) if !c.is_empty() => c,
        _ => return,
    };
    let id = match emote.get("id").and_then(|i| i.as_str()) {
        Some(i) if is_safe_id(i) => i,
        _ => return,
    };
    map.insert(
        code.to_string(),
        EmoteData {
            name: code.to_string(),
            url: format!("https://cdn.betterttv.net/emote/{id}/1x"),
        },
    );
}

fn add_ffz_emote(emote: &Value, map: &mut HashMap<String, EmoteData>) {
    let name = match emote.get("name").and_then(|n| n.as_str()) {
        Some(n) if !n.is_empty() => n,
        _ => return,
    };
    let id = match emote.get("id") {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) if is_safe_id(s) => s.clone(),
        _ => return,
    };
    map.insert(
        name.to_string(),
        EmoteData {
            name: name.to_string(),
            url: format!("https://cdn.frankerfacez.com/emoticon/{id}/1"),
        },
    );
}

fn push_text_word(tokens: &mut Vec<MessageToken>, word: &str) {
    if let Some(MessageToken::Text(ref mut prev)) = tokens.last_mut() {
        prev.push(' ');
        prev.push_str(word);
    } else {
        tokens.push(MessageToken::Text(word.to_string()));
    }
}

fn tokenize_text_with_emotes_capped(
    text: &str,
    emote_map: &HashMap<String, EmoteData>,
    emote_count: &mut usize,
) -> Vec<MessageToken> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut tokens: Vec<MessageToken> = Vec::new();
    for word in text.split(' ') {
        if word.is_empty() {
            continue;
        }
        if *emote_count < MAX_EMOTES_PER_MESSAGE {
            if let Some(emote) = emote_map.get(word) {
                *emote_count += 1;
                tokens.push(MessageToken::Emote(emote.clone()));
                continue;
            }
        }
        push_text_word(&mut tokens, word);
    }
    tokens
}

pub fn tokenize_text_with_emotes(
    text: &str,
    emote_map: &HashMap<String, EmoteData>,
) -> Vec<MessageToken> {
    let mut emote_count = 0;
    tokenize_text_with_emotes_capped(text, emote_map, &mut emote_count)
}

pub fn tokenize_message(
    text: &str,
    platform: Platform,
    emote_map: &HashMap<String, EmoteData>,
    twitch_emotes_tag: Option<&str>,
) -> Vec<MessageToken> {
    match platform {
        Platform::Twitch => tokenize_twitch_message(text, emote_map, twitch_emotes_tag),
        Platform::Kick => tokenize_kick_message(text, emote_map),
        Platform::YouTube | Platform::TikTok => tokenize_text_with_emotes(text, emote_map),
    }
}

fn tokenize_twitch_message(
    text: &str,
    emote_map: &HashMap<String, EmoteData>,
    emotes_tag: Option<&str>,
) -> Vec<MessageToken> {
    let tag = match emotes_tag.filter(|t| !t.is_empty()) {
        Some(t) => t,
        None => return tokenize_text_with_emotes(text, emote_map),
    };

    let mut positions: Vec<(usize, usize, String)> = Vec::new();
    for entry in tag.split('/') {
        if let Some((id, ranges)) = entry.split_once(':') {
            if !is_safe_id(id) {
                continue;
            }
            for range in ranges.split(',') {
                if let Some((s, e)) = range.split_once('-') {
                    if let (Ok(start), Ok(end)) = (s.parse::<usize>(), e.parse::<usize>()) {
                        if start <= end {
                            positions.push((start, end, id.to_string()));
                        }
                    }
                }
            }
        }
    }

    if positions.is_empty() {
        return tokenize_text_with_emotes(text, emote_map);
    }

    positions.sort_by_key(|p| p.0);
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut last_end = 0;
    let mut emote_count = 0;

    for (start, end, id) in positions {
        if start < last_end {
            continue;
        }
        if start > last_end && start <= chars.len() {
            let segment: String = chars[last_end..start].iter().collect();
            let segment = segment.trim();
            if !segment.is_empty() {
                tokens.extend(tokenize_text_with_emotes_capped(
                    segment,
                    emote_map,
                    &mut emote_count,
                ));
            }
        }
        let end_clamped = end.saturating_add(1).min(chars.len());
        let name: String = if start < end_clamped {
            chars[start..end_clamped].iter().collect()
        } else {
            String::new()
        };
        if emote_count < MAX_EMOTES_PER_MESSAGE {
            emote_count += 1;
            tokens.push(MessageToken::Emote(EmoteData {
                name,
                url: format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/1.0"),
            }));
        } else if !name.is_empty() {
            push_text_word(&mut tokens, &name);
        }
        last_end = end_clamped;
    }

    if last_end < chars.len() {
        let segment: String = chars[last_end..].iter().collect();
        let segment = segment.trim();
        if !segment.is_empty() {
            tokens.extend(tokenize_text_with_emotes_capped(
                segment,
                emote_map,
                &mut emote_count,
            ));
        }
    }

    tokens
}

fn kick_emote_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[emote:(\d+):([^\]]+)\]").expect("valid Kick emote regex"))
}

fn tokenize_kick_message(text: &str, emote_map: &HashMap<String, EmoteData>) -> Vec<MessageToken> {
    let re = kick_emote_regex();
    let mut tokens = Vec::new();
    let mut last_index = 0;
    let mut emote_count = 0;

    for caps in re.captures_iter(text) {
        let Some(m) = caps.get(0) else { continue };
        if m.start() > last_index {
            let segment = text[last_index..m.start()].trim();
            if !segment.is_empty() {
                tokens.extend(tokenize_text_with_emotes_capped(
                    segment,
                    emote_map,
                    &mut emote_count,
                ));
            }
        }
        let id = caps[1].to_string();
        let name = caps[2].to_string();
        if is_safe_id(&id) && emote_count < MAX_EMOTES_PER_MESSAGE {
            emote_count += 1;
            tokens.push(MessageToken::Emote(EmoteData {
                name,
                url: format!("https://files.kick.com/emotes/{id}/fullsize"),
            }));
        } else if !name.is_empty() {
            push_text_word(&mut tokens, &name);
        }
        last_index = m.end();
    }

    if last_index < text.len() {
        let segment = text[last_index..].trim();
        if !segment.is_empty() {
            tokens.extend(tokenize_text_with_emotes_capped(
                segment,
                emote_map,
                &mut emote_count,
            ));
        }
    }

    tokens
}

pub fn spawn_emote_download(url: String, tx: mpsc::Sender<AppEvent>, ctx: egui::Context) {
    tokio::spawn(async move {
        let _permit = match emote_download_semaphore().acquire().await {
            Ok(p) => p,
            Err(_) => return,
        };
        let result = fetch_and_decode_image(&url).await;
        let _ = tx.try_send(AppEvent::EmoteImageLoaded {
            url,
            frames: result,
        });
        ctx.request_repaint();
    });
}

async fn fetch_and_decode_image(url: &str) -> Option<Vec<EmoteFrame>> {
    if !is_allowed_emote_url(url) {
        return None;
    }

    let resp = emote_cdn_client().get(url).send().await.ok()?;
    let bytes = read_response_bytes_limited(resp, MAX_EMOTE_BYTES).await?;
    decode_emote_frames(&bytes)
}

fn emote_decode_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EMOTE_DIMENSION);
    limits.max_image_height = Some(MAX_EMOTE_DIMENSION);
    limits.max_alloc = Some(MAX_EMOTE_DECODE_ALLOC);
    limits
}

fn check_decoder_dimensions<D: ImageDecoder>(decoder: &mut D) -> bool {
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w > MAX_EMOTE_DIMENSION || h > MAX_EMOTE_DIMENSION {
        return false;
    }
    decoder.set_limits(emote_decode_limits()).is_ok()
}

fn clamp_delay_ms(numer_ms: u32, denom: u32) -> u32 {
    let raw = numer_ms.checked_div(denom).unwrap_or(100);
    if raw == 0 {
        100
    } else {
        raw.clamp(MIN_FRAME_DELAY_MS, MAX_FRAME_DELAY_MS)
    }
}

fn collect_animated_frames<'a, D: AnimationDecoder<'a>>(decoder: D) -> Option<Vec<EmoteFrame>> {
    let mut frames = Vec::new();
    let mut total_bytes: usize = 0;

    for frame_res in decoder.into_frames().take(MAX_ANIM_FRAMES) {
        let frame = frame_res.ok()?;
        let (num, den) = frame.delay().numer_denom_ms();
        let delay_ms = clamp_delay_ms(num, den);
        let rgba = frame.into_buffer();
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 || w > MAX_EMOTE_DIMENSION || h > MAX_EMOTE_DIMENSION {
            return None;
        }
        let frame_bytes = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        if total_bytes.saturating_add(frame_bytes) > MAX_ANIM_TOTAL_BYTES {
            break;
        }
        total_bytes += frame_bytes;
        let pixels = rgba.into_raw();
        frames.push(EmoteFrame {
            image: ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels),
            delay_ms,
        });
    }

    if frames.is_empty() {
        None
    } else {
        Some(frames)
    }
}

pub fn decode_emote_frames(bytes: &[u8]) -> Option<Vec<EmoteFrame>> {
    let format = image::guess_format(bytes).ok();

    if format == Some(ImageFormat::Gif) {
        if let Ok(mut decoder) = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)) {
            if !check_decoder_dimensions(&mut decoder) {
                return None;
            }
            if let Some(frames) = collect_animated_frames(decoder) {
                return Some(frames);
            }
        }
        return None;
    } else if format == Some(ImageFormat::WebP) {
        if let Ok(mut decoder) = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes)) {
            if !check_decoder_dimensions(&mut decoder) {
                return None;
            }
            if decoder.has_animation() {
                if let Some(frames) = collect_animated_frames(decoder) {
                    return Some(frames);
                }
                return None;
            }
        }
    }

    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    reader.limits(emote_decode_limits());

    let img = reader.decode().ok()?;
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let pixels = rgba.into_raw();
    Some(vec![EmoteFrame {
        image: ColorImage::from_rgba_unmultiplied(size, &pixels),
        delay_ms: 100,
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_only_https_official_emote_hosts() {
        assert!(is_allowed_emote_url(
            "https://cdn.7tv.app/emote/abc/1x.webp"
        ));
        assert!(is_allowed_emote_url(
            "https://cdn.betterttv.net/emote/123/1x"
        ));
        assert!(is_allowed_emote_url(
            "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0"
        ));
        assert!(is_allowed_emote_url(
            "https://files.kick.com/emotes/42/fullsize"
        ));
        assert!(is_allowed_emote_url("https://yt3.ggpht.com/abc=w24-h24"));

        assert!(!is_allowed_emote_url(
            "http://cdn.7tv.app/emote/abc/1x.webp"
        ));
        assert!(!is_allowed_emote_url("https://127.0.0.1/emote.png"));
        assert!(!is_allowed_emote_url(
            "https://evil.example/cdn.7tv.app/1x.webp"
        ));
        assert!(!is_allowed_emote_url(
            "https://user:pass@cdn.7tv.app/1x.webp"
        ));
        assert!(!is_allowed_emote_url("https://cdn.7tv.app:8443/1x.webp"));
        assert!(!is_allowed_emote_url("file:///C:/Windows/win.ini"));
    }

    #[test]
    fn tokenizes_twitch_and_kick_emotes() {
        let map = HashMap::new();

        let tw = tokenize_message("hello Kappa world", Platform::Twitch, &map, Some("25:6-10"));
        assert_eq!(tw.len(), 3);
        assert!(matches!(&tw[0], MessageToken::Text(t) if t == "hello"));
        assert!(matches!(&tw[1], MessageToken::Emote(e) if e.name == "Kappa"));
        assert!(matches!(&tw[2], MessageToken::Text(t) if t == "world"));

        let kick = tokenize_message("gg [emote:1234:KEKW]!", Platform::Kick, &map, None);
        assert_eq!(kick.len(), 3);
        assert!(matches!(&kick[1], MessageToken::Emote(e) if e.name == "KEKW"));
    }

    #[test]
    fn twitch_tokenizer_ignores_malformed_ranges_without_panicking() {
        let map = HashMap::new();
        let tokens = tokenize_message(
            "hi",
            Platform::Twitch,
            &map,
            Some("25:0-18446744073709551615"),
        );
        assert_eq!(tokens.len(), 1);
    }

    #[test]
    fn decodes_animated_gif_into_multiple_clamped_frames() {
        use image::{Delay, Frame, Rgba, RgbaImage};

        let mut buf = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut buf);
            let f1 = Frame::from_parts(
                RgbaImage::from_pixel(4, 4, Rgba([255, 0, 0, 255])),
                0,
                0,
                Delay::from_numer_denom_ms(10, 1),
            );
            let f2 = Frame::from_parts(
                RgbaImage::from_pixel(4, 4, Rgba([0, 255, 0, 255])),
                0,
                0,
                Delay::from_numer_denom_ms(120, 1),
            );
            encoder.encode_frames([f1, f2]).expect("encode gif");
        }

        let frames = decode_emote_frames(&buf).expect("decoded frames");
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].delay_ms, MIN_FRAME_DELAY_MS);
        assert_eq!(frames[1].delay_ms, 120);
        assert_eq!(frames[0].image.size, [4, 4]);
    }

    #[test]
    fn rejects_oversized_animated_gif_before_frame_allocation() {
        // Minimal GIF89a header claiming 4096x4096 logical screen dimensions
        let mut fake_gif = Vec::new();
        fake_gif.extend_from_slice(b"GIF89a");
        fake_gif.extend_from_slice(&4096u16.to_le_bytes()); // width
        fake_gif.extend_from_slice(&4096u16.to_le_bytes()); // height
        fake_gif.extend_from_slice(&[0x00, 0x00, 0x00, 0x3B]);
        assert!(decode_emote_frames(&fake_gif).is_none());
    }

    #[test]
    fn caps_kick_emotes_per_message() {
        let map = HashMap::new();
        let spam = (0..40)
            .map(|i| format!("[emote:{i}:e{i}]"))
            .collect::<Vec<_>>()
            .join(" ");
        let tokens = tokenize_message(&spam, Platform::Kick, &map, None);
        let emote_count = tokens
            .iter()
            .filter(|t| matches!(t, MessageToken::Emote(_)))
            .count();
        assert_eq!(emote_count, MAX_EMOTES_PER_MESSAGE);
    }
}
