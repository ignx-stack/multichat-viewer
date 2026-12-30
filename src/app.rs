use eframe::egui::{
    self, Color32, RichText, Rounding, Stroke, TextureHandle, TextureOptions, Vec2, ViewportCommand,
};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;
use tokio::sync::{mpsc, watch};

use crate::emotes::{spawn_emote_download, EmoteStore};
use crate::export::{export_messages, ExportFormat};
use crate::i18n::strings;
use crate::obs_overlay::ObsOverlayHandle;
use crate::services::spawn_service;
use crate::theme::{
    apply_visuals, draw_error_banner, draw_platform_badge, draw_role_pill, draw_theme_preview_card,
    paint_focus_ring, paint_glass_chrome, paint_vector_icon, spec_for, styled_primary_button,
    styled_secondary_button, BackdropCache, NavIcon, SurfaceStyle, ThemeSpec, GOLD_ACCENT,
    LIVE_RED,
};
use crate::tts_worker::TtsWorker;
use crate::types::{
    AppEvent, AppSettings, ChatMessage, ConnectedStream, Language, MessageToken, ObsOverlayTheme,
    PersistedState, Platform, ReplyTo, StreamPreset, StreamStatus, UiTheme,
};
use crate::utils::{
    extract_kick_chatroom_from_paste, parse_stream_url, platform_color,
    readable_author_color_for_bg,
};
use crate::window_opacity::set_window_opacity;

const MAX_MESSAGES: usize = 1000;
const MAX_EMOTE_CACHE: usize = 512;
const EVENT_CHANNEL_CAPACITY: usize = 2048;
const MAX_SAVED_STREAMS: usize = 32;

#[derive(Debug, Clone, Copy, Default)]
pub struct LaunchOptions {
    pub demo_mode: bool,
    pub start_stats: bool,
    pub language_override: Option<Language>,
    pub theme_override: Option<UiTheme>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Chat,
    Stats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Chat,
    Tts,
    Obs,
}

struct AnimatedEmote {
    frames: Vec<(TextureHandle, u32)>,
    total_duration_ms: u32,
}

impl AnimatedEmote {
    fn is_animated(&self) -> bool {
        self.frames.len() > 1 && self.total_duration_ms > 0
    }

    fn texture_at(&self, elapsed_ms: u64, animate: bool) -> &TextureHandle {
        if !animate || !self.is_animated() {
            return &self.frames[0].0;
        }
        let mut t = (elapsed_ms % self.total_duration_ms as u64) as u32;
        for (tex, delay) in &self.frames {
            if t < *delay {
                return tex;
            }
            t -= *delay;
        }
        &self.frames[0].0
    }
}

enum EmoteCacheEntry {
    Loading,
    Loaded(AnimatedEmote),
    Failed,
}

pub struct MultiChatApp {
    messages: Vec<ChatMessage>,
    streams: Vec<ConnectedStream>,
    cancels: HashMap<String, watch::Sender<bool>>,
    saved_streams: Vec<String>,
    presets: Vec<StreamPreset>,
    preset_name_input: String,
    settings: AppSettings,
    rx: mpsc::Receiver<AppEvent>,
    tx: mpsc::Sender<AppEvent>,
    emotes: EmoteStore,
    emote_cache: HashMap<String, (EmoteCacheEntry, u64)>,
    emote_cache_tick: u64,
    tts: TtsWorker,
    obs_overlay: Option<ObsOverlayHandle>,
    obs_error: Option<String>,

    active_tab: ActiveTab,
    platform_filter: Option<Platform>,
    donations_only_filter: bool,
    export_feedback: Option<(bool, String)>,
    quick_input: String,
    quick_input_error: Option<String>,
    search_filter: String,
    show_add_modal: bool,
    add_url_input: String,
    add_error: Option<String>,
    kick_helper_stream_id: Option<String>,
    kick_helper_slug: String,
    kick_helper_paste: String,
    kick_helper_error: Option<String>,
    show_settings_modal: bool,
    settings_tab: SettingsTab,
    auto_scroll: bool,
    unread_while_paused: usize,
    total_messages_seen: usize,
    initialized: bool,
    demo_mode: bool,
    pending_opacity_apply: bool,
    session_start: Instant,
    app_icon_tex: Option<TextureHandle>,
    backdrops: BackdropCache,
}

impl MultiChatApp {
    pub fn new(cc: &eframe::CreationContext<'_>, launch: LaunchOptions) -> Self {
        let (tx, rx) = mpsc::channel(EVENT_CHANNEL_CAPACITY);
        let mut persisted = if launch.demo_mode {
            PersistedState::default()
        } else {
            load_state()
        };
        if let Some(lang) = launch.language_override {
            persisted.settings.language = lang;
        }
        if let Some(theme) = launch.theme_override {
            persisted.settings.ui_theme = theme;
        }
        let emotes = EmoteStore::new();
        let tts = TtsWorker::spawn();
        tts.set_rate(persisted.settings.tts_rate);
        tts.set_volume(persisted.settings.tts_volume);

        if !launch.demo_mode {
            let emotes_clone = emotes.clone();
            tokio::spawn(async move {
                emotes_clone.load_global_emotes().await;
            });
        }

        apply_visuals(&cc.egui_ctx, spec_for(persisted.settings.ui_theme));

        let app_icon_tex = load_app_icon_texture(&cc.egui_ctx);

        Self {
            messages: Vec::new(),
            streams: Vec::new(),
            cancels: HashMap::new(),
            saved_streams: persisted.saved_streams,
            presets: persisted.presets,
            preset_name_input: String::new(),
            settings: persisted.settings,
            rx,
            tx,
            emotes,
            emote_cache: HashMap::new(),
            emote_cache_tick: 0,
            tts,
            obs_overlay: None,
            obs_error: None,
            active_tab: if launch.start_stats {
                ActiveTab::Stats
            } else {
                ActiveTab::Chat
            },
            platform_filter: None,
            donations_only_filter: false,
            export_feedback: None,
            quick_input: String::new(),
            quick_input_error: None,
            search_filter: String::new(),
            show_add_modal: false,
            add_url_input: String::new(),
            add_error: None,
            kick_helper_stream_id: None,
            kick_helper_slug: String::new(),
            kick_helper_paste: String::new(),
            kick_helper_error: None,
            show_settings_modal: false,
            settings_tab: SettingsTab::Appearance,
            auto_scroll: true,
            unread_while_paused: 0,
            total_messages_seen: 0,
            initialized: false,
            demo_mode: launch.demo_mode,
            pending_opacity_apply: true,
            session_start: Instant::now(),
            app_icon_tex,
            backdrops: BackdropCache::default(),
        }
    }

    fn load_demo_data(&mut self) {
        use jiff::ZonedDateTime;

        self.streams = vec![
            ConnectedStream {
                id: "twitch:ignx_live".into(),
                platform: Platform::Twitch,
                channel_name: "ignx_live".into(),
                url: "https://twitch.tv/ignx_live".into(),
                status: StreamStatus::Connected,
            },
            ConnectedStream {
                id: "youtube:dQw4w9WgXcQ".into(),
                platform: Platform::YouTube,
                channel_name: "Ignx Live".into(),
                url: "https://youtube.com/watch?v=dQw4w9WgXcQ".into(),
                status: StreamStatus::Connected,
            },
            ConnectedStream {
                id: "kick:ignx".into(),
                platform: Platform::Kick,
                channel_name: "ignx".into(),
                url: "https://kick.com/ignx".into(),
                status: StreamStatus::Connected,
            },
        ];

        let now = ZonedDateTime::now();
        let samples = match self.settings.language {
            Language::En => vec![
                ChatMessage {
                    platform: Platform::Twitch,
                    author_name: "ignx_live".into(),
                    author_color: "#9146FF".into(),
                    is_owner: true,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "Welcome to the stream! Testing MultiChat in Rust with Twitch, YouTube, and Kick.".into(),
                    )],
                    raw_text: "Welcome to the stream! Testing MultiChat in Rust with Twitch, YouTube, and Kick.".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::YouTube,
                    author_name: "ElenaDev".into(),
                    author_color: "#38BDF8".into(),
                    is_owner: false,
                    is_moderator: true,
                    tokens: vec![MessageToken::Text(
                        "Feels super smooth and the new design styles look awesome!".into(),
                    )],
                    raw_text: "Feels super smooth and the new design styles look awesome!".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Kick,
                    author_name: "KuroGG".into(),
                    author_color: "#53FC18".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "Finally reading Kick and Twitch in one window without opening 3 browsers".into(),
                    )],
                    raw_text: "Finally reading Kick and Twitch in one window without opening 3 browsers".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: Some(ReplyTo {
                        user: "ignx_live".into(),
                        text: "Testing MultiChat in Rust...".into(),
                    }),
                },
                ChatMessage {
                    platform: Platform::YouTube,
                    author_name: "Carlos_99".into(),
                    author_color: "#F97316".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "Here's a coffee to keep building in Rust!".into(),
                    )],
                    raw_text: "Here's a coffee to keep building in Rust!".into(),
                    timestamp: now.clone(),
                    is_donation: true,
                    donation_text: Some("Super Chat $5.00".into()),
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Twitch,
                    author_name: "Mod_Vega".into(),
                    author_color: "#22C55E".into(),
                    is_owner: false,
                    is_moderator: true,
                    tokens: vec![MessageToken::Text(
                        "Remember the repo is open source under the MIT license".into(),
                    )],
                    raw_text: "Remember the repo is open source under the MIT license".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Kick,
                    author_name: "NovaStream".into(),
                    author_color: "#EC4899".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: Vec::new(),
                    raw_text: String::new(),
                    timestamp: now.clone(),
                    is_donation: true,
                    donation_text: Some("gifted 5 subscriptions".into()),
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Twitch,
                    author_name: "Fer_Rust".into(),
                    author_color: "#A78BFA".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "How much RAM does this use? Probably under 40 MB compared to Electron".into(),
                    )],
                    raw_text: "How much RAM does this use? Probably under 40 MB compared to Electron".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Twitch,
                    author_name: "SoraClips".into(),
                    author_color: "#FACC15".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "Plus auto-reconnect and 7TV/BTTV/FFZ emotes, 10/10!".into(),
                    )],
                    raw_text: "Plus auto-reconnect and 7TV/BTTV/FFZ emotes, 10/10!".into(),
                    timestamp: now,
                    is_donation: true,
                    donation_text: Some("resubscribed (6 months) with Prime".into()),
                    reply_to: None,
                },
            ],
            Language::Es => vec![
                ChatMessage {
                    platform: Platform::Twitch,
                    author_name: "ignx_live".into(),
                    author_color: "#9146FF".into(),
                    is_owner: true,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "¡Bienvenidos al directo! Probando el multichat en Rust con Twitch, YouTube y Kick.".into(),
                    )],
                    raw_text: "¡Bienvenidos al directo! Probando el multichat en Rust con Twitch, YouTube y Kick.".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::YouTube,
                    author_name: "ElenaDev".into(),
                    author_color: "#38BDF8".into(),
                    is_owner: false,
                    is_moderator: true,
                    tokens: vec![MessageToken::Text(
                        "¡Se ve súper fluido y los nuevos estilos quedan brutales!".into(),
                    )],
                    raw_text: "¡Se ve súper fluido y los nuevos estilos quedan brutales!".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Kick,
                    author_name: "KuroGG".into(),
                    author_color: "#53FC18".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "Por fin leer Kick y Twitch en la misma ventana sin abrir 3 navegadores".into(),
                    )],
                    raw_text: "Por fin leer Kick y Twitch en la misma ventana sin abrir 3 navegadores".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: Some(ReplyTo {
                        user: "ignx_live".into(),
                        text: "Probando el multichat en Rust...".into(),
                    }),
                },
                ChatMessage {
                    platform: Platform::YouTube,
                    author_name: "Carlos_99".into(),
                    author_color: "#F97316".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "¡Toma un café para seguir programando en Rust!".into(),
                    )],
                    raw_text: "¡Toma un café para seguir programando en Rust!".into(),
                    timestamp: now.clone(),
                    is_donation: true,
                    donation_text: Some("Super Chat €5.00".into()),
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Twitch,
                    author_name: "Mod_Vega".into(),
                    author_color: "#22C55E".into(),
                    is_owner: false,
                    is_moderator: true,
                    tokens: vec![MessageToken::Text(
                        "Recordad que el repo es open source y con licencia MIT".into(),
                    )],
                    raw_text: "Recordad que el repo es open source y con licencia MIT".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Kick,
                    author_name: "NovaStream".into(),
                    author_color: "#EC4899".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: Vec::new(),
                    raw_text: String::new(),
                    timestamp: now.clone(),
                    is_donation: true,
                    donation_text: Some("ha regalado 5 suscripciones".into()),
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Twitch,
                    author_name: "Fer_Rust".into(),
                    author_color: "#A78BFA".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "¿Cuánta RAM consume esto? Seguro que ni 40 MB comparado con Electron".into(),
                    )],
                    raw_text: "¿Cuánta RAM consume esto? Seguro que ni 40 MB comparado con Electron".into(),
                    timestamp: now.clone(),
                    is_donation: false,
                    donation_text: None,
                    reply_to: None,
                },
                ChatMessage {
                    platform: Platform::Twitch,
                    author_name: "SoraClips".into(),
                    author_color: "#FACC15".into(),
                    is_owner: false,
                    is_moderator: false,
                    tokens: vec![MessageToken::Text(
                        "¡Y con reconexión automática y emotes 7TV/BTTV/FFZ, mis dieces!".into(),
                    )],
                    raw_text: "¡Y con reconexión automática y emotes 7TV/BTTV/FFZ, mis dieces!".into(),
                    timestamp: now,
                    is_donation: true,
                    donation_text: Some("se ha resuscrito (6 meses) con Prime".into()),
                    reply_to: None,
                },
            ],
        };

        self.total_messages_seen = samples.len();
        self.messages = samples;
    }

    fn connect_stream(&mut self, url: &str, ctx: &egui::Context) -> Result<(), String> {
        let tr = strings(self.settings.language);
        let parsed = parse_stream_url(url).ok_or_else(|| tr.err_parse_url.to_string())?;
        let display_name = if parsed.platform == Platform::Kick {
            parsed
                .channel
                .split('#')
                .next()
                .unwrap_or(&parsed.channel)
                .to_string()
        } else {
            parsed.channel.clone()
        };
        let id = format!("{}:{}", parsed.platform.as_str(), display_name);

        if self.streams.iter().any(|s| s.id == id) {
            return Err(format!(
                "{} {}",
                tr.err_already_connected_prefix, display_name
            ));
        }

        let stream = ConnectedStream {
            id: id.clone(),
            platform: parsed.platform,
            channel_name: display_name,
            url: url.to_string(),
            status: StreamStatus::Connecting,
        };
        self.streams.push(stream);

        if !self.saved_streams.iter().any(|u| u == url) {
            self.saved_streams.push(url.to_string());
            self.persist_config();
        }

        let cancel_tx = spawn_service(
            parsed.platform,
            parsed.channel,
            id.clone(),
            self.tx.clone(),
            ctx.clone(),
            self.emotes.clone(),
        );
        self.cancels.insert(id, cancel_tx);
        Ok(())
    }

    fn disconnect_stream(&mut self, id: &str) {
        if let Some(cancel) = self.cancels.remove(id) {
            let _ = cancel.send(true);
        }
        if let Some(pos) = self.streams.iter().position(|s| s.id == id) {
            let removed = self.streams.remove(pos);
            self.saved_streams.retain(|u| u != &removed.url);
            self.persist_config();
        }
    }

    fn reconnect_stream(&mut self, id: &str, ctx: &egui::Context) {
        if let Some(cancel) = self.cancels.remove(id) {
            let _ = cancel.send(true);
        }
        let Some(stream) = self.streams.iter_mut().find(|s| s.id == id) else {
            return;
        };
        let Some(parsed) = parse_stream_url(&stream.url) else {
            return;
        };
        stream.status = StreamStatus::Connecting;
        let cancel_tx = spawn_service(
            parsed.platform,
            parsed.channel,
            stream.id.clone(),
            self.tx.clone(),
            ctx.clone(),
            self.emotes.clone(),
        );
        self.cancels.insert(stream.id.clone(), cancel_tx);
    }

    fn persist_config(&self) {
        if self.demo_mode {
            return;
        }
        save_state(&PersistedState {
            settings: self.settings.clone(),
            saved_streams: self.saved_streams.clone(),
            presets: self.presets.clone(),
        });
    }

    fn save_current_preset(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() || self.streams.is_empty() {
            return;
        }
        let urls: Vec<String> = self.streams.iter().map(|s| s.url.clone()).collect();
        if let Some(existing) = self
            .presets
            .iter_mut()
            .find(|pr| pr.name.eq_ignore_ascii_case(trimmed))
        {
            existing.name = trimmed.to_string();
            existing.urls = urls;
        } else {
            self.presets.push(StreamPreset {
                name: trimmed.to_string(),
                urls,
            });
        }
        self.persist_config();
    }

    fn apply_preset(&mut self, urls: &[String], ctx: &egui::Context) {
        let ids: Vec<String> = self.streams.iter().map(|s| s.id.clone()).collect();
        for id in ids {
            if let Some(cancel) = self.cancels.remove(&id) {
                let _ = cancel.send(true);
            }
        }
        self.streams.clear();
        self.saved_streams.clear();
        for url in urls {
            let _ = self.connect_stream(url, ctx);
        }
        self.persist_config();
    }

    fn delete_preset(&mut self, name: &str) {
        self.presets.retain(|pr| pr.name != name);
        self.persist_config();
    }

    fn sync_obs_overlay(&mut self) {
        if !self.settings.obs_overlay_enabled {
            if let Some(handle) = self.obs_overlay.take() {
                handle.stop();
            }
            self.obs_error = None;
            return;
        }
        let port = self.settings.obs_overlay_port.max(1024);
        if let Some(ref handle) = self.obs_overlay {
            if handle.port() == port {
                return;
            }
        }
        if let Some(old) = self.obs_overlay.take() {
            old.stop();
        }
        match ObsOverlayHandle::start(port) {
            Ok(handle) => {
                self.obs_overlay = Some(handle);
                self.obs_error = None;
            }
            Err(e) => {
                self.obs_error = Some(e);
            }
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                AppEvent::Message(msg) => {
                    if self.settings.ignore_bot_commands
                        && msg.raw_text.trim_start().starts_with('!')
                    {
                        continue;
                    }
                    if self.is_user_muted(&msg.author_name) {
                        continue;
                    }
                    if self.settings.tts_enabled {
                        let should_read = !self.settings.tts_donations_only || msg.is_donation;
                        if should_read {
                            let tr = strings(self.settings.language);
                            let action = msg.donation_text.as_deref().unwrap_or(tr.tts_says);
                            let text = if msg.raw_text.is_empty() {
                                format!("{} {}", msg.author_name, action)
                            } else {
                                format!("{} {} {}", msg.author_name, action, msg.raw_text)
                            };
                            self.tts.speak(text);
                        }
                    }
                    if let Some(ref overlay) = self.obs_overlay {
                        overlay.broadcast(&msg);
                    }
                    self.total_messages_seen += 1;
                    if !self.auto_scroll {
                        self.unread_while_paused += 1;
                    }
                    self.messages.push(msg);
                    if self.messages.len() > MAX_MESSAGES {
                        let excess = self.messages.len() - MAX_MESSAGES;
                        self.messages.drain(0..excess);
                    }
                }
                AppEvent::Status { stream_id, status } => {
                    if let Some(s) = self.streams.iter_mut().find(|s| s.id == stream_id) {
                        s.status = status;
                    }
                }
                AppEvent::Metadata {
                    stream_id,
                    channel_name,
                    twitch_user_id,
                } => {
                    let mut ch_for_emotes = None;
                    if let Some(s) = self.streams.iter_mut().find(|s| s.id == stream_id) {
                        if let Some(name) = channel_name {
                            s.channel_name = name;
                        }
                        if twitch_user_id.is_some() {
                            ch_for_emotes = Some(s.channel_name.clone());
                        }
                    }
                    if let (Some(uid), Some(ch_name)) = (twitch_user_id, ch_for_emotes) {
                        let emotes = self.emotes.clone();
                        tokio::spawn(async move {
                            emotes.load_twitch_channel_emotes(&uid, &ch_name).await;
                        });
                    }
                }
                AppEvent::EmoteImageLoaded { url, frames } => {
                    if !self.emote_cache.contains_key(&url)
                        && self.emote_cache.len() >= MAX_EMOTE_CACHE
                    {
                        self.evict_one_emote_cache_entry();
                    }
                    let entry = match frames {
                        Some(frame_list) if !frame_list.is_empty() => {
                            let mut loaded = Vec::with_capacity(frame_list.len());
                            let mut total_duration_ms: u32 = 0;
                            for (i, frame) in frame_list.into_iter().enumerate() {
                                let tex = ctx.load_texture(
                                    format!("{url}#{i}"),
                                    frame.image,
                                    TextureOptions::LINEAR,
                                );
                                total_duration_ms =
                                    total_duration_ms.saturating_add(frame.delay_ms);
                                loaded.push((tex, frame.delay_ms));
                            }
                            EmoteCacheEntry::Loaded(AnimatedEmote {
                                frames: loaded,
                                total_duration_ms,
                            })
                        }
                        _ => EmoteCacheEntry::Failed,
                    };
                    self.emote_cache_tick = self.emote_cache_tick.wrapping_add(1);
                    self.emote_cache.insert(url, (entry, self.emote_cache_tick));
                }
            }
        }
    }

    fn evict_one_emote_cache_entry(&mut self) -> bool {
        let victim = self
            .emote_cache
            .iter()
            .filter(|(_, (entry, _))| matches!(entry, EmoteCacheEntry::Failed))
            .min_by_key(|(_, (_, tick))| *tick)
            .or_else(|| {
                self.emote_cache
                    .iter()
                    .filter(|(_, (entry, _))| !matches!(entry, EmoteCacheEntry::Loading))
                    .min_by_key(|(_, (_, tick))| *tick)
            })
            .map(|(k, _)| k.clone());

        if let Some(key) = victim {
            self.emote_cache.remove(&key);
            true
        } else {
            false
        }
    }

    fn is_highlighted(&self, msg: &ChatMessage) -> bool {
        if self.settings.highlight_words.trim().is_empty() {
            return false;
        }
        let lower = msg.raw_text.to_lowercase();
        self.settings
            .highlight_words
            .split(',')
            .map(|w| w.trim().to_lowercase())
            .filter(|w| !w.is_empty())
            .any(|w| lower.contains(&w))
    }

    fn is_user_muted(&self, author: &str) -> bool {
        let lower = author.to_lowercase();
        self.settings.muted_users.iter().any(|u| u == &lower)
    }

    fn mute_user(&mut self, author: &str) {
        let lower = author.trim().to_lowercase();
        if !lower.is_empty() && !self.settings.muted_users.iter().any(|u| u == &lower) {
            self.settings.muted_users.push(lower);
            self.persist_config();
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (ctrl_n, ctrl_k_or_f, ctrl_comma, ctrl_p, esc) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                cmd && i.key_pressed(egui::Key::N),
                cmd && (i.key_pressed(egui::Key::K) || i.key_pressed(egui::Key::F)),
                cmd && i.key_pressed(egui::Key::Comma),
                cmd && i.key_pressed(egui::Key::P),
                i.key_pressed(egui::Key::Escape),
            )
        });

        if ctrl_n {
            self.add_error = None;
            self.show_add_modal = true;
        }
        if ctrl_k_or_f {
            self.active_tab = ActiveTab::Chat;
            ctx.memory_mut(|m| m.request_focus(egui::Id::new("quick_input")));
        }
        if ctrl_comma {
            self.show_settings_modal = !self.show_settings_modal;
        }
        if ctrl_p {
            self.auto_scroll = !self.auto_scroll;
            if self.auto_scroll {
                self.unread_while_paused = 0;
            }
        }
        if esc {
            if self.kick_helper_stream_id.is_some() {
                self.kick_helper_stream_id = None;
                self.kick_helper_paste.clear();
                self.kick_helper_error = None;
            } else if self.show_add_modal {
                self.show_add_modal = false;
                self.add_error = None;
            } else if self.show_settings_modal {
                self.show_settings_modal = false;
            } else if !self.search_filter.is_empty() {
                self.search_filter.clear();
                self.quick_input.clear();
            }
        }
    }

    fn platform_msg_count(&self, p: Platform) -> usize {
        self.messages.iter().filter(|m| m.platform == p).count()
    }

    fn format_elapsed(&self) -> String {
        let secs = self.session_start.elapsed().as_secs();
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        format!("{h:02}:{m:02}:{s:02}")
    }
}

impl eframe::App for MultiChatApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.initialized {
            self.initialized = true;
            if self.demo_mode {
                self.load_demo_data();
            } else {
                if self.settings.always_on_top {
                    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(
                        egui::WindowLevel::AlwaysOnTop,
                    ));
                }
                let urls = self.saved_streams.clone();
                for url in urls {
                    let _ = self.connect_stream(&url, ctx);
                }
                if self.settings.obs_overlay_enabled {
                    self.sync_obs_overlay();
                }
            }
        }

        if self.pending_opacity_apply {
            self.pending_opacity_apply = false;
            set_window_opacity(frame, self.settings.opacity);
        }

        self.drain_events(ctx);
        self.handle_shortcuts(ctx);
        let tr = strings(self.settings.language);
        let s = spec_for(self.settings.ui_theme);

        ctx.request_repaint_after(std::time::Duration::from_secs(1));

        // Paint seamless atmospheric backdrop for Frutiger Aero & Frosted Aurora themes.
        self.backdrops.paint(ctx, s.backdrop);

        let auto_narrow = ctx.screen_rect().width() < 760.0;
        let sidebar_compact = self.settings.sidebar_collapsed || auto_narrow;
        let sidebar_w = if sidebar_compact { 64.0 } else { 204.0 };

        let sidebar_resp = egui::SidePanel::left("studio_sidebar")
            .exact_width(sidebar_w)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(s.bg_sidebar)
                    .inner_margin(egui::Margin::symmetric(
                        if sidebar_compact { 8.0 } else { 12.0 },
                        14.0,
                    ))
                    .stroke(Stroke::new(1.0_f32, s.border_hairline)),
            )
            .show(ctx, |ui| {
                if sidebar_compact {
                    ui.vertical_centered(|ui| {
                        if let Some(ref tex) = self.app_icon_tex {
                            ui.add(
                                egui::Image::new(tex)
                                    .fit_to_exact_size(Vec2::splat(30.0))
                                    .rounding(Rounding::same(8.0)),
                            );
                        }
                        if !auto_narrow {
                            ui.add_space(6.0);
                            if draw_icon_button(
                                ui,
                                NavIcon::ExpandRight,
                                tr.sidebar_toggle_tooltip,
                                s,
                            ) {
                                self.settings.sidebar_collapsed = false;
                                self.persist_config();
                            }
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        if let Some(ref tex) = self.app_icon_tex {
                            ui.add(
                                egui::Image::new(tex)
                                    .fit_to_exact_size(Vec2::splat(30.0))
                                    .rounding(Rounding::same(8.0)),
                            );
                        }
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.label(
                                RichText::new("MultiChat")
                                    .color(s.text_primary)
                                    .size(15.5)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                    .color(s.text_muted)
                                    .size(11.0),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if draw_icon_button(
                                ui,
                                NavIcon::CollapseLeft,
                                tr.sidebar_toggle_tooltip,
                                s,
                            ) {
                                self.settings.sidebar_collapsed = true;
                                self.persist_config();
                            }
                        });
                    });
                }

                ui.add_space(16.0);

                if draw_sidebar_nav_item(
                    ui,
                    NavIcon::Chat,
                    tr.nav_chat,
                    self.active_tab == ActiveTab::Chat && !self.show_settings_modal,
                    sidebar_compact,
                    s,
                ) {
                    self.active_tab = ActiveTab::Chat;
                    self.show_settings_modal = false;
                }
                ui.add_space(5.0);
                if draw_sidebar_nav_item(
                    ui,
                    NavIcon::Stats,
                    tr.nav_stats,
                    self.active_tab == ActiveTab::Stats && !self.show_settings_modal,
                    sidebar_compact,
                    s,
                ) {
                    self.active_tab = ActiveTab::Stats;
                    self.show_settings_modal = false;
                }
                ui.add_space(5.0);
                if draw_sidebar_nav_item(
                    ui,
                    NavIcon::Settings,
                    tr.nav_settings,
                    self.show_settings_modal,
                    sidebar_compact,
                    s,
                ) {
                    self.show_settings_modal = !self.show_settings_modal;
                }

                if !sidebar_compact && !self.presets.is_empty() {
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new(tr.presets_title.to_uppercase())
                            .color(s.text_muted)
                            .size(11.0)
                            .strong(),
                    );
                    ui.add_space(6.0);
                    let mut preset_to_apply: Option<Vec<String>> = None;
                    for preset in &self.presets {
                        if styled_secondary_button(
                            ui,
                            &format!("{}  ·  {}", preset.name, preset.urls.len()),
                            false,
                            None,
                            Vec2::new(ui.available_width(), 28.0),
                            s,
                        )
                        .clicked()
                        {
                            preset_to_apply = Some(preset.urls.clone());
                        }
                        ui.add_space(3.0);
                    }
                    if let Some(urls) = preset_to_apply {
                        self.apply_preset(&urls, ctx);
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    let connected_count = self
                        .streams
                        .iter()
                        .filter(|st| st.status == StreamStatus::Connected)
                        .count();
                    let any_connected = connected_count > 0;
                    let dot_color = if any_connected {
                        s.live_green
                    } else {
                        s.text_muted
                    };
                    let status_text = if any_connected {
                        tr.status_live
                    } else {
                        tr.status_idle
                    };

                    if sidebar_compact {
                        let card_resp = egui::Frame::none()
                            .fill(s.bg_card)
                            .rounding(Rounding::same(s.card_rounding.min(10.0)))
                            .stroke(Stroke::new(1.0_f32, s.border_hairline))
                            .inner_margin(egui::Margin::symmetric(6.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.add_space(4.0);
                                    draw_status_dot(ui, dot_color, 8.0);
                                    if any_connected {
                                        ui.label(
                                            RichText::new(format!("{connected_count}"))
                                                .color(s.live_green)
                                                .monospace()
                                                .size(11.0)
                                                .strong(),
                                        );
                                    }
                                });
                            });
                        paint_glass_chrome(
                            ui.painter(),
                            card_resp.response.rect,
                            s.card_rounding.min(10.0),
                            s,
                        );
                    } else {
                        let card_resp = egui::Frame::none()
                            .fill(s.bg_card)
                            .rounding(Rounding::same(s.card_rounding))
                            .stroke(Stroke::new(1.0_f32, s.border_hairline))
                            .inner_margin(egui::Margin::symmetric(11.0, 9.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(self.format_elapsed())
                                        .color(s.text_muted)
                                        .monospace()
                                        .size(11.5),
                                );
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    draw_status_dot(ui, dot_color, 7.5);
                                    ui.label(
                                        RichText::new(status_text)
                                            .color(s.text_primary)
                                            .size(12.5)
                                            .strong(),
                                    );
                                    if any_connected {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!("{connected_count}"))
                                                        .color(s.live_green)
                                                        .monospace()
                                                        .size(11.5)
                                                        .strong(),
                                                );
                                            },
                                        );
                                    }
                                });
                            });
                        paint_glass_chrome(
                            ui.painter(),
                            card_resp.response.rect,
                            s.card_rounding,
                            s,
                        );

                        ui.add_space(8.0);

                        // Quick theme switcher pill right above the live status card.
                        let active_theme_name = theme_display_name(self.settings.ui_theme);
                        let (pill_rect, pill_resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 30.0),
                            egui::Sense::click(),
                        );
                        let pill_bg = if pill_resp.hovered() {
                            s.bg_hover
                        } else {
                            s.bg_card
                        };
                        ui.painter().rect_filled(
                            pill_rect,
                            Rounding::same(s.button_rounding),
                            pill_bg,
                        );
                        paint_glass_chrome(ui.painter(), pill_rect, s.button_rounding, s);
                        ui.painter().rect_stroke(
                            pill_rect,
                            Rounding::same(s.button_rounding),
                            Stroke::new(
                                1.0_f32,
                                if pill_resp.hovered() {
                                    s.accent
                                } else {
                                    s.border_hairline
                                },
                            ),
                        );
                        let sw = s.preview_swatches;
                        let dot_rim = if s.is_light {
                            Color32::from_rgba_unmultiplied(0, 0, 0, 48)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 64)
                        };
                        for (i, c) in sw.iter().enumerate() {
                            let center = egui::pos2(
                                pill_rect.min.x + 12.0 + (i as f32) * 6.0,
                                pill_rect.center().y,
                            );
                            ui.painter().circle_filled(center, 3.8, *c);
                            ui.painter()
                                .circle_stroke(center, 3.8, Stroke::new(0.8_f32, dot_rim));
                        }
                        ui.painter().text(
                            egui::pos2(pill_rect.min.x + 36.0, pill_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            active_theme_name,
                            egui::FontId::proportional(11.5),
                            s.text_primary,
                        );
                        if pill_resp.has_focus() {
                            paint_focus_ring(ui.painter(), pill_rect, s.button_rounding, s);
                        }
                        if pill_resp.on_hover_text(tr.quick_theme_tooltip).clicked() {
                            let idx = UiTheme::ALL
                                .iter()
                                .position(|&t| t == self.settings.ui_theme)
                                .unwrap_or(0);
                            self.settings.ui_theme = UiTheme::ALL[(idx + 1) % UiTheme::ALL.len()];
                            apply_visuals(ctx, spec_for(self.settings.ui_theme));
                            self.persist_config();
                        }
                    }
                });
            });
        if s.style != SurfaceStyle::FlatStudio {
            paint_glass_chrome(
                &ctx.layer_painter(sidebar_resp.response.layer_id),
                sidebar_resp.response.rect,
                0.0,
                s,
            );
        }

        let header_resp = egui::TopBottomPanel::top("studio_header")
            .frame(
                egui::Frame::none()
                    .fill(s.bg_header)
                    .inner_margin(egui::Margin::symmetric(18.0, 12.0))
                    .stroke(Stroke::new(1.0_f32, s.border_hairline)),
            )
            .show(ctx, |ui| {
                let show_header_counters = ui.available_width() >= 560.0;
                ui.horizontal(|ui| {
                    let any_connected = self
                        .streams
                        .iter()
                        .any(|st| st.status == StreamStatus::Connected);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            draw_status_dot(
                                ui,
                                if any_connected {
                                    LIVE_RED
                                } else {
                                    s.text_muted
                                },
                                8.0,
                            );
                            ui.label(
                                RichText::new(tr.header_title)
                                    .color(s.text_primary)
                                    .size(16.5)
                                    .strong(),
                            );
                        });
                        ui.label(
                            RichText::new("Twitch · YouTube · Kick")
                                .color(s.text_muted)
                                .size(11.5),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if styled_primary_button(ui, tr.btn_add, Vec2::new(76.0, 29.0), s).clicked()
                        {
                            self.add_error = None;
                            self.show_add_modal = true;
                        }

                        if styled_secondary_button(
                            ui,
                            tr.btn_clear,
                            false,
                            None,
                            Vec2::new(60.0, 29.0),
                            s,
                        )
                        .clicked()
                        {
                            self.messages.clear();
                        }

                        if show_header_counters {
                            ui.add_space(6.0);

                            for platform in [Platform::Kick, Platform::YouTube, Platform::Twitch] {
                                let count = self.platform_msg_count(platform);
                                let p_col = platform_color(platform);
                                let is_selected = self.platform_filter == Some(platform);
                                let label = format!("{}  {}", platform.short_label(), count);
                                let resp = styled_secondary_button(
                                    ui,
                                    &label,
                                    is_selected,
                                    Some(p_col),
                                    Vec2::new(54.0, 27.0),
                                    s,
                                );
                                if resp.clicked() {
                                    self.active_tab = ActiveTab::Chat;
                                    self.platform_filter = if is_selected {
                                        None
                                    } else {
                                        Some(platform)
                                    };
                                }
                            }
                        }
                    });
                });

                if self.active_tab == ActiveTab::Chat && !self.streams.is_empty() {
                    ui.add_space(9.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        let mut to_disconnect: Option<String> = None;
                        let mut to_reconnect: Option<String> = None;
                        let mut to_kick_helper: Option<(String, String)> = None;
                        for stream in &self.streams {
                            let status_color = match stream.status {
                                StreamStatus::Connected => s.live_green,
                                StreamStatus::Connecting => s.warning,
                                StreamStatus::Error(_) => s.danger,
                                StreamStatus::Disconnected => s.text_muted,
                            };
                            let is_kick_403 = stream.platform == Platform::Kick
                                && matches!(stream.status, StreamStatus::Error(ref e) if e.contains("403"));

                            let chip_resp = egui::Frame::none()
                                .fill(s.bg_card)
                                .rounding(Rounding::same(s.button_rounding))
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if matches!(stream.status, StreamStatus::Error(_)) {
                                        s.danger
                                    } else {
                                        s.border_subtle
                                    },
                                ))
                                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        draw_platform_badge(ui, stream.platform, 10.0, s);
                                        draw_status_dot(ui, status_color, 6.5);
                                        ui.label(
                                            RichText::new(&stream.channel_name)
                                                .color(s.text_primary)
                                                .size(11.5),
                                        );
                                        if let StreamStatus::Error(ref e) = stream.status {
                                            let summary = truncate_inline_error(e, 34);
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} {summary}",
                                                    tr.status_error_prefix
                                                ))
                                                .color(s.danger)
                                                .size(11.0)
                                                .strong(),
                                            )
                                            .on_hover_text(e);
                                        }
                                        if is_kick_403 {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(tr.btn_kick_fix)
                                                            .color(s.warning)
                                                            .size(11.0)
                                                            .strong(),
                                                    )
                                                    .wrap_mode(egui::TextWrapMode::Extend)
                                                    .small(),
                                                )
                                                .clicked()
                                            {
                                                to_kick_helper = Some((
                                                    stream.id.clone(),
                                                    stream.channel_name.clone(),
                                                ));
                                            }
                                        } else if matches!(
                                            stream.status,
                                            StreamStatus::Error(_) | StreamStatus::Disconnected
                                        ) && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(tr.btn_retry)
                                                        .color(s.warning)
                                                        .size(11.0),
                                                )
                                                .wrap_mode(egui::TextWrapMode::Extend)
                                                .small(),
                                            )
                                            .clicked()
                                        {
                                            to_reconnect = Some(stream.id.clone());
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("×")
                                                        .color(s.text_muted)
                                                        .size(12.0),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            to_disconnect = Some(stream.id.clone());
                                        }
                                    });
                                });
                            if s.style == SurfaceStyle::FrutigerAero {
                                paint_glass_chrome(
                                    ui.painter(),
                                    chip_resp.response.rect,
                                    s.button_rounding,
                                    s,
                                );
                            }
                        }
                        if let Some((id, slug)) = to_kick_helper {
                            self.kick_helper_stream_id = Some(id);
                            self.kick_helper_slug = slug;
                            self.kick_helper_paste.clear();
                            self.kick_helper_error = None;
                        }
                        if let Some(id) = to_reconnect {
                            self.reconnect_stream(&id, ctx);
                        }
                        if let Some(id) = to_disconnect {
                            self.disconnect_stream(&id);
                        }
                    });
                }
            });
        if s.style != SurfaceStyle::FlatStudio {
            paint_glass_chrome(
                &ctx.layer_painter(header_resp.response.layer_id),
                header_resp.response.rect,
                0.0,
                s,
            );
        }

        if self.active_tab == ActiveTab::Chat {
            let bottom_resp = egui::TopBottomPanel::bottom("studio_bottom_bar")
                .frame(
                    egui::Frame::none()
                        .fill(s.bg_bottom)
                        .inner_margin(egui::Margin::symmetric(18.0, 10.0))
                        .stroke(Stroke::new(1.0_f32, s.border_hairline)),
                )
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        let all_selected = self.platform_filter.is_none();
                        if styled_secondary_button(
                            ui,
                            tr.filter_all,
                            all_selected,
                            None,
                            Vec2::new(56.0, 27.0),
                            s,
                        )
                        .clicked()
                        {
                            self.platform_filter = None;
                        }

                        for platform in [Platform::Twitch, Platform::YouTube, Platform::Kick] {
                            let selected = self.platform_filter == Some(platform);
                            let p_col = platform_color(platform);
                            if styled_secondary_button(
                                ui,
                                platform.short_label(),
                                selected,
                                Some(p_col),
                                Vec2::new(40.0, 27.0),
                                s,
                            )
                            .clicked()
                            {
                                self.platform_filter = if selected { None } else { Some(platform) };
                            }
                        }

                        if styled_secondary_button(
                            ui,
                            tr.filter_donations,
                            self.donations_only_filter,
                            Some(GOLD_ACCENT),
                            Vec2::new(80.0, 27.0),
                            s,
                        )
                        .clicked()
                        {
                            self.donations_only_filter = !self.donations_only_filter;
                        }

                        if !self.search_filter.is_empty() {
                            let filter_chip = format!(
                                "{} {} ×",
                                tr.filter_active_label,
                                truncate_inline_error(&self.search_filter, 24)
                            );
                            if styled_secondary_button(
                                ui,
                                &filter_chip,
                                true,
                                Some(s.accent),
                                Vec2::new(64.0, 27.0),
                                s,
                            )
                            .clicked()
                            {
                                self.search_filter.clear();
                                self.quick_input.clear();
                                self.quick_input_error = None;
                            }
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let scroll_label = if self.auto_scroll {
                                tr.scroll_auto.to_string()
                            } else if self.unread_while_paused > 0 {
                                format!("{} (+{})", tr.scroll_paused, self.unread_while_paused)
                            } else {
                                tr.scroll_paused.to_string()
                            };
                            let scroll_col = if self.auto_scroll {
                                s.live_green
                            } else if self.unread_while_paused > 0 {
                                s.warning
                            } else {
                                s.text_muted
                            };
                            if styled_secondary_button(
                                ui,
                                &scroll_label,
                                false,
                                Some(scroll_col),
                                Vec2::new(112.0, 27.0),
                                s,
                            )
                            .on_hover_text(tr.scroll_tooltip)
                            .clicked()
                            {
                                self.auto_scroll = !self.auto_scroll;
                                if self.auto_scroll {
                                    self.unread_while_paused = 0;
                                }
                            }
                        });
                    });

                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        let btn_w = 38.0;
                        let spacing = ui.spacing().item_spacing.x;
                        let input_width =
                            (ui.available_width() - btn_w - spacing - 20.0).max(120.0);
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.quick_input)
                                .id(egui::Id::new("quick_input"))
                                .hint_text(tr.quick_input_hint)
                                .desired_width(input_width)
                                .margin(egui::Margin::symmetric(10.0, 7.0)),
                        );
                        if resp.changed() {
                            self.quick_input_error = None;
                        }

                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                        let send_resp = styled_primary_button(ui, "", Vec2::new(btn_w, 32.0), s);
                        paint_vector_icon(
                            ui.painter(),
                            send_resp.rect,
                            NavIcon::SendArrow,
                            s.accent_text,
                        );
                        let send_clicked = send_resp.clicked();

                        if send_clicked || enter {
                            let txt = self.quick_input.trim().to_string();
                            if txt.is_empty() {
                                self.search_filter.clear();
                                self.quick_input_error = None;
                            } else if parse_stream_url(&txt).is_some() {
                                match self.connect_stream(&txt, ctx) {
                                    Ok(()) => {
                                        self.quick_input.clear();
                                        self.quick_input_error = None;
                                    }
                                    Err(e) => {
                                        self.quick_input_error = Some(e);
                                    }
                                }
                            } else if looks_like_stream_url(&txt) {
                                self.quick_input_error = Some(tr.err_parse_url.to_string());
                            } else {
                                self.search_filter = txt.to_lowercase();
                                self.quick_input_error = None;
                            }
                        }

                        if !self.search_filter.is_empty() && self.quick_input.is_empty() {
                            self.search_filter.clear();
                        }
                    });

                    if let Some(ref err) = self.quick_input_error {
                        ui.add_space(6.0);
                        draw_error_banner(ui, err, s);
                    }
                });
            if s.style != SurfaceStyle::FlatStudio {
                paint_glass_chrome(
                    &ctx.layer_painter(bottom_resp.response.layer_id),
                    bottom_resp.response.rect,
                    0.0,
                    s,
                );
            }
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(s.bg_dark)
                    .inner_margin(egui::Margin::symmetric(18.0, 12.0)),
            )
            .show(ctx, |ui| {
                if self.active_tab == ActiveTab::Stats {
                    self.render_stats_view(ui);
                    return;
                }

                if self.streams.is_empty() && self.messages.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.22);
                        let empty_card = egui::Frame::none()
                            .fill(if s.style == SurfaceStyle::FlatStudio {
                                Color32::TRANSPARENT
                            } else {
                                s.bg_card
                            })
                            .rounding(Rounding::same(s.modal_rounding))
                            .stroke(if s.style == SurfaceStyle::FlatStudio {
                                Stroke::NONE
                            } else {
                                Stroke::new(1.0_f32, s.border_subtle)
                            })
                            .inner_margin(egui::Margin::symmetric(34.0, 28.0))
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    if let Some(ref tex) = self.app_icon_tex {
                                        ui.add(
                                            egui::Image::new(tex)
                                                .fit_to_exact_size(Vec2::splat(64.0))
                                                .rounding(Rounding::same(16.0)),
                                        );
                                        ui.add_space(14.0);
                                    }
                                    ui.label(
                                        RichText::new(tr.empty_title)
                                            .color(s.text_primary)
                                            .size(22.0)
                                            .strong(),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(tr.empty_subtitle)
                                            .color(s.text_muted)
                                            .size(13.5),
                                    );
                                    ui.add_space(20.0);
                                    if styled_primary_button(
                                        ui,
                                        tr.empty_cta,
                                        Vec2::new(220.0, 38.0),
                                        s,
                                    )
                                    .clicked()
                                    {
                                        self.show_add_modal = true;
                                    }
                                });
                            });
                        if s.style != SurfaceStyle::FlatStudio {
                            paint_glass_chrome(
                                ui.painter(),
                                empty_card.response.rect,
                                s.modal_rounding,
                                s,
                            );
                        }
                    });
                    return;
                }

                let font_size = self.settings.font_size;
                let emote_size = (font_size * 1.55).max(18.0);
                let elapsed_ms = self.session_start.elapsed().as_millis() as u64;
                let mut has_visible_animated_emote = false;
                let mut urls_to_fetch: Vec<String> = Vec::new();
                let mut action_filter_author: Option<String> = None;
                let mut action_mute_author: Option<String> = None;

                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .stick_to_bottom(self.auto_scroll)
                    .show(ui, |ui| {
                        let compact = self.settings.compact_mode;
                        ui.spacing_mut().item_spacing.y = if compact {
                            2.5
                        } else if s.style == SurfaceStyle::FlatStudio {
                            4.0
                        } else {
                            6.0
                        };
                        let mut visible_idx: usize = 0;

                        for msg in &self.messages {
                            if self.is_user_muted(&msg.author_name) {
                                continue;
                            }
                            if self.donations_only_filter && !msg.is_donation {
                                continue;
                            }
                            if let Some(pf) = self.platform_filter {
                                if msg.platform != pf {
                                    continue;
                                }
                            }
                            if !self.search_filter.is_empty() {
                                let matches_text =
                                    msg.raw_text.to_lowercase().contains(&self.search_filter);
                                let matches_author =
                                    msg.author_name.to_lowercase().contains(&self.search_filter);
                                if !matches_text && !matches_author {
                                    continue;
                                }
                            }

                            let highlighted = self.is_highlighted(msg);
                            let row_fill = if msg.is_donation {
                                s.donation_row_bg
                            } else if highlighted {
                                s.accent_soft
                            } else if visible_idx % 2 == 1 {
                                s.bg_row_alt
                            } else {
                                s.bg_row_even
                            };
                            let row_stroke = if msg.is_donation {
                                Stroke::new(1.0_f32, s.donation_row_border)
                            } else if highlighted {
                                Stroke::new(1.0_f32, s.accent)
                            } else if s.style != SurfaceStyle::FlatStudio {
                                Stroke::new(1.0_f32, s.border_hairline)
                            } else {
                                Stroke::NONE
                            };
                            let left_bar_color = if msg.is_donation {
                                Some(s.donation_bar)
                            } else if highlighted {
                                Some(s.accent)
                            } else {
                                None
                            };
                            visible_idx += 1;

                            let row_rounding = if compact {
                                (s.card_rounding * 0.55).max(5.0)
                            } else if s.style == SurfaceStyle::FlatStudio {
                                7.0
                            } else {
                                s.card_rounding - 2.0
                            };

                            let frame_resp = egui::Frame::none()
                                .fill(row_fill)
                                .stroke(row_stroke)
                                .rounding(Rounding::same(row_rounding))
                                .inner_margin(egui::Margin {
                                    left: 12.0,
                                    right: 12.0,
                                    top: if compact { 4.0 } else { 7.5 },
                                    bottom: if compact { 4.0 } else { 7.5 },
                                })
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());

                                    if let Some(ref reply) = msg.reply_to {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            let (bar_rect, _) = ui.allocate_exact_size(
                                                Vec2::new(2.5, 13.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                bar_rect,
                                                Rounding::same(1.2),
                                                s.accent,
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "@{}: \u{201C}{}\u{201D}",
                                                    reply.user, reply.text
                                                ))
                                                .color(s.text_muted)
                                                .italics()
                                                .size((font_size - 2.0).max(11.0)),
                                            );
                                        });
                                        ui.add_space(3.0);
                                    }

                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;

                                        draw_platform_badge(
                                            ui,
                                            msg.platform,
                                            (font_size - 4.0).max(10.0),
                                            s,
                                        );

                                        if self.settings.show_timestamps {
                                            ui.label(
                                                RichText::new(
                                                    msg.timestamp.strftime("%H:%M").to_string(),
                                                )
                                                .color(s.text_muted)
                                                .monospace()
                                                .size((font_size - 2.5).max(11.0)),
                                            );
                                        }

                                        if msg.is_owner {
                                            draw_role_pill(
                                                ui,
                                                "HOST",
                                                GOLD_ACCENT,
                                                (font_size - 4.0).max(10.0),
                                                s,
                                            );
                                        } else if msg.is_moderator {
                                            draw_role_pill(
                                                ui,
                                                "MOD",
                                                s.live_green,
                                                (font_size - 4.0).max(10.0),
                                                s,
                                            );
                                        }

                                        let author_col = readable_author_color_for_bg(
                                            &msg.author_color,
                                            s.is_light,
                                        );
                                        let author_resp = ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(&msg.author_name)
                                                        .color(author_col)
                                                        .strong()
                                                        .size(font_size),
                                                )
                                                .sense(egui::Sense::click()),
                                            )
                                            .on_hover_text(tr.author_hover);
                                        author_resp.context_menu(|ui| {
                                            if !msg.raw_text.is_empty()
                                                && ui.button(tr.ctx_copy_msg).clicked()
                                            {
                                                ctx.copy_text(msg.raw_text.clone());
                                                ui.close_menu();
                                            }
                                            if ui.button(tr.ctx_copy_user).clicked() {
                                                ctx.copy_text(msg.author_name.clone());
                                                ui.close_menu();
                                            }
                                            if ui.button(tr.ctx_filter_user).clicked() {
                                                action_filter_author =
                                                    Some(msg.author_name.clone());
                                                ui.close_menu();
                                            }
                                            if ui.button(tr.ctx_mute_user).clicked() {
                                                action_mute_author = Some(msg.author_name.clone());
                                                ui.close_menu();
                                            }
                                        });

                                        if let Some(ref don) = msg.donation_text {
                                            egui::Frame::none()
                                                .fill(s.donation_pill_bg)
                                                .rounding(Rounding::same(5.5))
                                                .inner_margin(egui::Margin::symmetric(7.0, 1.5))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(don)
                                                            .color(s.donation_pill_fg)
                                                            .strong()
                                                            .size((font_size - 1.5).max(10.5)),
                                                    );
                                                });
                                        }

                                        if msg.tokens.is_empty() && !msg.raw_text.is_empty() {
                                            ui.label(
                                                RichText::new(&msg.raw_text)
                                                    .color(s.text_primary)
                                                    .size(font_size),
                                            );
                                        } else {
                                            for token in &msg.tokens {
                                                match token {
                                                    MessageToken::Text(t) => {
                                                        ui.label(
                                                            RichText::new(t)
                                                                .color(s.text_primary)
                                                                .size(font_size),
                                                        );
                                                    }
                                                    MessageToken::Emote(emote) => {
                                                        match self.emote_cache.get_mut(&emote.url) {
                                                            Some((
                                                                EmoteCacheEntry::Loaded(anim),
                                                                tick,
                                                            )) => {
                                                                self.emote_cache_tick = self
                                                                    .emote_cache_tick
                                                                    .wrapping_add(1);
                                                                *tick = self.emote_cache_tick;
                                                                if anim.is_animated() {
                                                                    has_visible_animated_emote =
                                                                        true;
                                                                }
                                                                let tex = anim.texture_at(
                                                                    elapsed_ms,
                                                                    self.settings.animate_emotes,
                                                                );
                                                                let resp = ui.add(
                                                                    egui::Image::new(tex)
                                                                        .fit_to_exact_size(
                                                                            Vec2::splat(emote_size),
                                                                        ),
                                                                );
                                                                resp.on_hover_text(&emote.name);
                                                            }
                                                            Some((EmoteCacheEntry::Loading, _)) => {
                                                                let (ph_rect, ph_resp) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::splat(emote_size),
                                                                        egui::Sense::hover(),
                                                                    );
                                                                ui.painter().rect_filled(
                                                                    ph_rect,
                                                                    Rounding::same(4.0),
                                                                    s.bg_hover,
                                                                );
                                                                ph_resp.on_hover_text(&emote.name);
                                                            }
                                                            Some((EmoteCacheEntry::Failed, _)) => {
                                                                ui.label(
                                                                    RichText::new(&emote.name)
                                                                        .color(s.text_primary)
                                                                        .size(font_size),
                                                                );
                                                            }
                                                            None => {
                                                                urls_to_fetch
                                                                    .push(emote.url.clone());
                                                                let (ph_rect, ph_resp) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::splat(emote_size),
                                                                        egui::Sense::hover(),
                                                                    );
                                                                ui.painter().rect_filled(
                                                                    ph_rect,
                                                                    Rounding::same(4.0),
                                                                    s.bg_hover,
                                                                );
                                                                ph_resp.on_hover_text(&emote.name);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    });
                                });

                            if s.style == SurfaceStyle::FrutigerAero {
                                let r = frame_resp.response.rect;
                                let top_rim = egui::Rect::from_min_max(
                                    egui::pos2(r.min.x + 8.0, r.min.y + 1.0),
                                    egui::pos2(r.max.x - 8.0, r.min.y + 2.0),
                                );
                                ui.painter().rect_filled(
                                    top_rim,
                                    Rounding::same(1.0),
                                    s.glass_inner_bevel,
                                );
                            }

                            if let Some(bar_col) = left_bar_color {
                                let rect = frame_resp.response.rect;
                                let bar = egui::Rect::from_min_max(
                                    egui::pos2(rect.min.x + 1.5, rect.min.y + 4.0),
                                    egui::pos2(rect.min.x + 4.5, rect.max.y - 4.0),
                                );
                                ui.painter().rect_filled(bar, Rounding::same(2.0), bar_col);
                            }
                        }
                    });

                if has_visible_animated_emote && self.settings.animate_emotes {
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                }

                if let Some(author) = action_filter_author {
                    self.quick_input = author.clone();
                    self.search_filter = author.to_lowercase();
                }
                if let Some(author) = action_mute_author {
                    self.mute_user(&author);
                }

                for url in urls_to_fetch {
                    if !self.emote_cache.contains_key(&url) {
                        if self.emote_cache.len() >= MAX_EMOTE_CACHE
                            && !self.evict_one_emote_cache_entry()
                        {
                            break;
                        }
                        self.emote_cache_tick = self.emote_cache_tick.wrapping_add(1);
                        self.emote_cache.insert(
                            url.clone(),
                            (EmoteCacheEntry::Loading, self.emote_cache_tick),
                        );
                        spawn_emote_download(url, self.tx.clone(), ctx.clone());
                    }
                }
            });

        if self.show_add_modal || self.show_settings_modal || self.kick_helper_stream_id.is_some() {
            egui::Area::new(egui::Id::new("modal_scrim"))
                .order(egui::Order::Middle)
                .fixed_pos(egui::pos2(0.0, 0.0))
                .show(ctx, |ui| {
                    let screen = ctx.screen_rect();
                    let resp = ui.allocate_rect(screen, egui::Sense::click());
                    ui.painter()
                        .rect_filled(screen, Rounding::ZERO, s.scrim_color);
                    if resp.clicked() {
                        self.show_add_modal = false;
                        self.show_settings_modal = false;
                        self.add_error = None;
                        self.kick_helper_stream_id = None;
                        self.kick_helper_paste.clear();
                        self.kick_helper_error = None;
                    }
                });
        }

        if let Some(stream_id) = self.kick_helper_stream_id.clone() {
            let mut open = true;
            let slug = self.kick_helper_slug.clone();
            let api_url = format!("https://kick.com/api/v2/channels/{slug}");
            let detected_id = extract_kick_chatroom_from_paste(&self.kick_helper_paste);

            let kick_win_resp = egui::Window::new(tr.modal_kick_title)
                .id(egui::Id::new("modal_kick_helper"))
                .order(egui::Order::Foreground)
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .frame(
                    egui::Frame::none()
                        .fill(s.bg_modal)
                        .rounding(Rounding::same(s.modal_rounding))
                        .stroke(Stroke::new(1.0_f32, s.border_subtle))
                        .inner_margin(egui::Margin::same(18.0)),
                )
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let modal_w = (ctx.screen_rect().width() - 48.0).clamp(280.0, 450.0);
                    ui.set_width(modal_w);
                    if draw_modal_header(ui, &format!("{} — {slug}", tr.modal_kick_title), s) {
                        open = false;
                    }
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(tr.modal_kick_step1)
                            .color(s.text_secondary)
                            .size(12.5),
                    );
                    ui.add_space(8.0);
                    if styled_primary_button(
                        ui,
                        tr.modal_kick_open_browser,
                        Vec2::new(148.0, 30.0),
                        s,
                    )
                    .clicked()
                    {
                        ctx.open_url(egui::OpenUrl::new_tab(api_url.clone()));
                    }
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&api_url)
                                .color(s.text_muted)
                                .monospace()
                                .size(11.0),
                        )
                        .wrap(),
                    );

                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(tr.modal_kick_step2)
                            .color(s.text_secondary)
                            .size(12.5),
                    );
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .id_salt("kick_helper_paste_scroll")
                        .max_height(88.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut self.kick_helper_paste)
                                    .hint_text(tr.modal_kick_paste_hint)
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY)
                                    .margin(egui::Margin::symmetric(10.0, 8.0)),
                            );
                        });

                    if let Some(cid) = detected_id {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("{} #{cid}", tr.modal_kick_detected))
                                .color(s.live_green)
                                .monospace()
                                .size(12.0)
                                .strong(),
                        );
                    } else if let Some(ref err) = self.kick_helper_error {
                        ui.add_space(6.0);
                        draw_error_banner(ui, err, s);
                    }

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if styled_primary_button(ui, tr.btn_connect, Vec2::new(96.0, 30.0), s)
                            .clicked()
                        {
                            if let Some(chatroom_id) = detected_id {
                                let new_url = format!("https://kick.com/{slug}#{chatroom_id}");
                                if let Some(stream) =
                                    self.streams.iter_mut().find(|st| st.id == stream_id)
                                {
                                    let old_url = stream.url.clone();
                                    stream.url = new_url.clone();
                                    if let Some(saved) =
                                        self.saved_streams.iter_mut().find(|u| **u == old_url)
                                    {
                                        *saved = new_url;
                                    } else if !self.saved_streams.contains(&new_url) {
                                        self.saved_streams.push(new_url);
                                    }
                                }
                                self.persist_config();
                                self.reconnect_stream(&stream_id, ctx);
                                open = false;
                            } else {
                                self.kick_helper_error = Some(tr.modal_kick_err.to_string());
                            }
                        }
                        if styled_secondary_button(
                            ui,
                            tr.btn_cancel,
                            false,
                            None,
                            Vec2::new(82.0, 30.0),
                            s,
                        )
                        .clicked()
                        {
                            open = false;
                        }
                    });
                });
            if let Some(ref win) = kick_win_resp {
                paint_glass_chrome(
                    &ctx.layer_painter(win.response.layer_id),
                    win.response.rect,
                    s.modal_rounding,
                    s,
                );
            }

            if !open {
                self.kick_helper_stream_id = None;
                self.kick_helper_paste.clear();
                self.kick_helper_error = None;
            }
        }

        if self.show_add_modal {
            let mut open = true;
            let add_win_resp = egui::Window::new(tr.modal_add_title)
                .id(egui::Id::new("modal_add_stream"))
                .order(egui::Order::Foreground)
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .frame(
                    egui::Frame::none()
                        .fill(s.bg_modal)
                        .rounding(Rounding::same(s.modal_rounding))
                        .stroke(Stroke::new(1.0_f32, s.border_subtle))
                        .inner_margin(egui::Margin::same(18.0)),
                )
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let modal_w = (ctx.screen_rect().width() - 48.0).clamp(280.0, 452.0);
                    ui.set_width(modal_w);
                    if draw_modal_header(ui, tr.modal_add_title, s) {
                        open = false;
                    }
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(tr.modal_add_prompt)
                            .color(s.text_secondary)
                            .size(12.5),
                    );
                    ui.add_space(6.0);

                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.add_url_input)
                            .hint_text(tr.modal_add_hint)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(10.0, 8.0)),
                    );

                    let enter_pressed =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    if let Some(ref err) = self.add_error {
                        ui.add_space(6.0);
                        draw_error_banner(ui, err, s);
                    }

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let connect_clicked =
                            styled_primary_button(ui, tr.btn_connect, Vec2::new(96.0, 30.0), s)
                                .clicked();
                        if connect_clicked || enter_pressed {
                            let url = self.add_url_input.trim().to_string();
                            match self.connect_stream(&url, ctx) {
                                Ok(()) => {
                                    self.add_url_input.clear();
                                    self.add_error = None;
                                    self.show_add_modal = false;
                                }
                                Err(e) => {
                                    self.add_error = Some(e);
                                }
                            }
                        }
                        if styled_secondary_button(
                            ui,
                            tr.btn_cancel,
                            false,
                            None,
                            Vec2::new(82.0, 30.0),
                            s,
                        )
                        .clicked()
                        {
                            self.show_add_modal = false;
                            self.add_error = None;
                        }
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(tr.presets_title.to_uppercase())
                            .color(s.text_muted)
                            .size(11.0)
                            .strong(),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let save_btn_w = 132.0;
                        let spacing = ui.spacing().item_spacing.x;
                        let input_w =
                            (ui.available_width() - save_btn_w - spacing - 20.0).max(140.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.preset_name_input)
                                .hint_text(tr.preset_name_hint)
                                .desired_width(input_w)
                                .margin(egui::Margin::symmetric(10.0, 7.0)),
                        );
                        let can_save =
                            !self.streams.is_empty() && !self.preset_name_input.trim().is_empty();
                        if ui
                            .add_enabled(
                                can_save,
                                egui::Button::new(
                                    RichText::new(tr.btn_save_preset)
                                        .color(s.text_primary)
                                        .size(12.0),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend)
                                .fill(s.bg_card)
                                .stroke(Stroke::new(1.0_f32, s.border_subtle))
                                .rounding(Rounding::same(s.button_rounding))
                                .min_size(Vec2::new(save_btn_w, 30.0)),
                            )
                            .on_disabled_hover_text(tr.preset_save_disabled_hint)
                            .clicked()
                        {
                            let name = self.preset_name_input.clone();
                            self.save_current_preset(&name);
                            self.preset_name_input.clear();
                        }
                    });

                    if !self.presets.is_empty() {
                        ui.add_space(8.0);
                        let mut to_load: Option<Vec<String>> = None;
                        let mut to_delete: Option<String> = None;
                        for preset in &self.presets {
                            egui::Frame::none()
                                .fill(s.bg_card)
                                .rounding(Rounding::same(s.button_rounding))
                                .stroke(Stroke::new(1.0_f32, s.border_hairline))
                                .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{}  ·  {}",
                                                preset.name,
                                                preset.urls.len()
                                            ))
                                            .color(s.text_primary)
                                            .size(12.0),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("×")
                                                                .color(s.text_muted)
                                                                .size(12.0),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    to_delete = Some(preset.name.clone());
                                                }
                                                if ui.small_button(tr.btn_load_preset).clicked() {
                                                    to_load = Some(preset.urls.clone());
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        }
                        if let Some(urls) = to_load {
                            self.apply_preset(&urls, ctx);
                            self.show_add_modal = false;
                        }
                        if let Some(name) = to_delete {
                            self.delete_preset(&name);
                        }
                    }
                });
            if let Some(ref win) = add_win_resp {
                paint_glass_chrome(
                    &ctx.layer_painter(win.response.layer_id),
                    win.response.rect,
                    s.modal_rounding,
                    s,
                );
            }
            if !open {
                self.show_add_modal = false;
                self.add_error = None;
            }
        }

        if self.show_settings_modal {
            let mut open = true;
            let mut changed = false;
            let settings_win_resp = egui::Window::new(tr.modal_settings_title)
                .id(egui::Id::new("modal_settings"))
                .order(egui::Order::Foreground)
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .default_height(560.0)
                .frame(
                    egui::Frame::none()
                        .fill(s.bg_modal)
                        .rounding(Rounding::same(s.modal_rounding))
                        .stroke(Stroke::new(1.0_f32, s.border_subtle))
                        .inner_margin(egui::Margin::same(18.0)),
                )
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let modal_w = (ctx.screen_rect().width() - 48.0).clamp(320.0, 512.0);
                    ui.set_width(modal_w);
                    if draw_modal_header(ui, tr.modal_settings_title, s) {
                        open = false;
                    }
                    ui.add_space(10.0);

                    // Clean equal-width 4-tab bar aligned flush with modal edges.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let tab_w = ((ui.available_width() - 18.0) / 4.0).max(76.0);
                        for (tab, label) in [
                            (SettingsTab::Appearance, tr.tab_appearance),
                            (SettingsTab::Chat, tr.tab_chat),
                            (SettingsTab::Tts, tr.tab_tts),
                            (SettingsTab::Obs, tr.tab_obs),
                        ] {
                            let selected = self.settings_tab == tab;
                            if styled_secondary_button(
                                ui,
                                label,
                                selected,
                                None,
                                Vec2::new(tab_w, 28.0),
                                s,
                            )
                            .clicked()
                            {
                                self.settings_tab = tab;
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(10.0);

                    let max_h = (ctx.screen_rect().height() - 160.0).clamp(320.0, 560.0);
                    egui::ScrollArea::vertical()
                        .max_height(max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;

                            match self.settings_tab {
                                SettingsTab::Appearance => {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(tr.setting_language)
                                                .color(s.text_secondary)
                                                .size(12.5),
                                        );
                                        if styled_secondary_button(
                                            ui,
                                            "English",
                                            self.settings.language == Language::En,
                                            None,
                                            Vec2::new(72.0, 26.0),
                                            s,
                                        )
                                        .clicked()
                                        {
                                            self.settings.language = Language::En;
                                            changed = true;
                                        }
                                        if styled_secondary_button(
                                            ui,
                                            "Castellano",
                                            self.settings.language == Language::Es,
                                            None,
                                            Vec2::new(82.0, 26.0),
                                            s,
                                        )
                                        .clicked()
                                        {
                                            self.settings.language = Language::Es;
                                            changed = true;
                                        }
                                    });

                                    ui.add_space(4.0);
                                    let theme_card_w =
                                        ((ui.available_width() - 24.0) / 4.0).max(96.0);
                                    ui.label(
                                        RichText::new(tr.theme_group_styled.to_uppercase())
                                            .color(s.text_muted)
                                            .size(11.0)
                                            .strong(),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                        for (theme, title, sub) in [
                                            (
                                                UiTheme::FrutigerAero,
                                                theme_display_name(UiTheme::FrutigerAero),
                                                tr.theme_sub_aero,
                                            ),
                                            (
                                                UiTheme::FrutigerAquaNight,
                                                theme_display_name(UiTheme::FrutigerAquaNight),
                                                tr.theme_sub_aqua_night,
                                            ),
                                            (
                                                UiTheme::FrostedAurora,
                                                theme_display_name(UiTheme::FrostedAurora),
                                                tr.theme_sub_aurora,
                                            ),
                                        ] {
                                            if draw_theme_preview_card(
                                                ui,
                                                theme,
                                                title,
                                                sub,
                                                self.settings.ui_theme == theme,
                                                theme_card_w,
                                                s,
                                            ) {
                                                self.settings.ui_theme = theme;
                                                apply_visuals(ctx, spec_for(theme));
                                                changed = true;
                                            }
                                        }
                                    });

                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(tr.theme_group_classic.to_uppercase())
                                            .color(s.text_muted)
                                            .size(11.0)
                                            .strong(),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                        for (theme, title, sub) in [
                                            (
                                                UiTheme::NeonViolet,
                                                theme_display_name(UiTheme::NeonViolet),
                                                tr.theme_sub_studio,
                                            ),
                                            (
                                                UiTheme::MidnightSlate,
                                                theme_display_name(UiTheme::MidnightSlate),
                                                tr.theme_sub_slate,
                                            ),
                                            (
                                                UiTheme::CyberEmerald,
                                                theme_display_name(UiTheme::CyberEmerald),
                                                tr.theme_sub_emerald,
                                            ),
                                            (
                                                UiTheme::HighContrast,
                                                theme_display_name(UiTheme::HighContrast),
                                                tr.theme_sub_contrast,
                                            ),
                                        ] {
                                            if draw_theme_preview_card(
                                                ui,
                                                theme,
                                                title,
                                                sub,
                                                self.settings.ui_theme == theme,
                                                theme_card_w,
                                                s,
                                            ) {
                                                self.settings.ui_theme = theme;
                                                apply_visuals(ctx, spec_for(theme));
                                                changed = true;
                                            }
                                        }
                                    });

                                    ui.add_space(4.0);
                                    ui.separator();

                                    if ui
                                        .checkbox(
                                            &mut self.settings.compact_mode,
                                            tr.setting_compact_mode,
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }

                                    if ui
                                        .checkbox(
                                            &mut self.settings.always_on_top,
                                            tr.setting_always_on_top,
                                        )
                                        .changed()
                                    {
                                        let level = if self.settings.always_on_top {
                                            egui::WindowLevel::AlwaysOnTop
                                        } else {
                                            egui::WindowLevel::Normal
                                        };
                                        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
                                        changed = true;
                                    }

                                    ui.horizontal(|ui| {
                                        ui.label(tr.setting_opacity);
                                        if ui
                                            .add(
                                                egui::Slider::new(
                                                    &mut self.settings.opacity,
                                                    0.2..=1.0,
                                                )
                                                .step_by(0.05),
                                            )
                                            .changed()
                                        {
                                            self.pending_opacity_apply = true;
                                            changed = true;
                                        }
                                    });
                                }
                                SettingsTab::Chat => {
                                    if ui
                                        .checkbox(
                                            &mut self.settings.show_timestamps,
                                            tr.setting_show_timestamps,
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }

                                    if ui
                                        .checkbox(
                                            &mut self.settings.ignore_bot_commands,
                                            tr.setting_ignore_bot_cmds,
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }

                                    if ui
                                        .checkbox(
                                            &mut self.settings.animate_emotes,
                                            tr.setting_animate_emotes,
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }

                                    ui.horizontal(|ui| {
                                        ui.label(tr.setting_font_size);
                                        if ui
                                            .add(egui::Slider::new(
                                                &mut self.settings.font_size,
                                                11.0..=24.0,
                                            ))
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                    });

                                    ui.separator();
                                    ui.label(tr.setting_highlight_words);
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(
                                                &mut self.settings.highlight_words,
                                            )
                                            .desired_width(f32::INFINITY)
                                            .margin(egui::Margin::symmetric(10.0, 7.0)),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }

                                    if !self.settings.muted_users.is_empty() {
                                        ui.separator();
                                        ui.label(format!(
                                            "{} ({}):",
                                            tr.setting_muted_users,
                                            self.settings.muted_users.len()
                                        ));
                                        let mut to_unmute: Option<String> = None;
                                        ui.horizontal_wrapped(|ui| {
                                            for muted in &self.settings.muted_users {
                                                egui::Frame::none()
                                                    .fill(s.bg_card)
                                                    .rounding(Rounding::same(8.0))
                                                    .stroke(Stroke::new(1.0_f32, s.border_subtle))
                                                    .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(muted)
                                                                    .color(s.text_primary)
                                                                    .size(11.5),
                                                            );
                                                            if ui
                                                                .small_button(
                                                                    RichText::new("×")
                                                                        .color(s.text_muted),
                                                                )
                                                                .clicked()
                                                            {
                                                                to_unmute = Some(muted.clone());
                                                            }
                                                        });
                                                    });
                                            }
                                        });
                                        if let Some(u) = to_unmute {
                                            self.settings.muted_users.retain(|m| m != &u);
                                            changed = true;
                                        }
                                    }
                                }
                                SettingsTab::Tts => {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .checkbox(
                                                &mut self.settings.tts_enabled,
                                                tr.setting_tts_enable,
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        if self.settings.tts_enabled
                                            && ui.small_button(tr.btn_tts_stop).clicked()
                                        {
                                            self.tts.stop();
                                        }
                                    });
                                    ui.add_enabled_ui(self.settings.tts_enabled, |ui| {
                                        if ui
                                            .checkbox(
                                                &mut self.settings.tts_donations_only,
                                                tr.setting_tts_donations_only,
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        ui.horizontal(|ui| {
                                            ui.label(tr.setting_tts_rate);
                                            if ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut self.settings.tts_rate,
                                                        0.5..=2.0,
                                                    )
                                                    .step_by(0.1)
                                                    .suffix("x"),
                                                )
                                                .changed()
                                            {
                                                self.tts.set_rate(self.settings.tts_rate);
                                                changed = true;
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(tr.setting_tts_volume);
                                            if ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut self.settings.tts_volume,
                                                        0.0..=1.0,
                                                    )
                                                    .step_by(0.05),
                                                )
                                                .changed()
                                            {
                                                self.tts.set_volume(self.settings.tts_volume);
                                                changed = true;
                                            }
                                        });
                                    });
                                }
                                SettingsTab::Obs => {
                                    let mut obs_changed = false;
                                    if ui
                                        .checkbox(
                                            &mut self.settings.obs_overlay_enabled,
                                            tr.setting_obs_overlay,
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                        obs_changed = true;
                                    }
                                    ui.add_enabled_ui(self.settings.obs_overlay_enabled, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(tr.setting_obs_port);
                                            if ui
                                                .add(
                                                    egui::DragValue::new(
                                                        &mut self.settings.obs_overlay_port,
                                                    )
                                                    .range(1024..=65535),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                                obs_changed = true;
                                            }
                                            if let Some(ref handle) = self.obs_overlay {
                                                let url = handle.url_with_settings(&self.settings);
                                                if ui.small_button(tr.btn_copy_url).clicked() {
                                                    ctx.copy_text(url);
                                                }
                                                if ui.small_button(tr.btn_obs_test).clicked() {
                                                    handle.send_test_message();
                                                }
                                            }
                                        });
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(tr.setting_obs_theme);
                                            for (theme, label) in [
                                                (ObsOverlayTheme::Neon, "Neon"),
                                                (ObsOverlayTheme::Minimal, "Minimal"),
                                                (ObsOverlayTheme::Compact, "Compact"),
                                                (ObsOverlayTheme::FrutigerAero, "Frutiger Aero"),
                                            ] {
                                                if styled_secondary_button(
                                                    ui,
                                                    label,
                                                    self.settings.obs_overlay_theme == theme,
                                                    None,
                                                    Vec2::new(66.0, 26.0),
                                                    s,
                                                )
                                                .clicked()
                                                {
                                                    self.settings.obs_overlay_theme = theme;
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(tr.setting_font_size);
                                            if ui
                                                .add(
                                                    egui::DragValue::new(
                                                        &mut self.settings.obs_overlay_font_size,
                                                    )
                                                    .range(12..=32)
                                                    .suffix("px"),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            ui.label(tr.setting_obs_fade);
                                            if ui
                                                .add(
                                                    egui::DragValue::new(
                                                        &mut self.settings.obs_overlay_fade_secs,
                                                    )
                                                    .range(0..=300)
                                                    .suffix("s"),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            if ui
                                                .checkbox(
                                                    &mut self.settings.obs_overlay_show_badges,
                                                    tr.setting_obs_badges,
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            if ui
                                                .checkbox(
                                                    &mut self.settings.obs_overlay_show_timestamps,
                                                    tr.setting_show_timestamps,
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        });
                                        if let Some(ref handle) = self.obs_overlay {
                                            let url = handle.url_with_settings(&self.settings);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(url)
                                                        .color(s.live_green)
                                                        .monospace()
                                                        .size(11.0),
                                                )
                                                .wrap(),
                                            );
                                        }
                                    });
                                    if obs_changed {
                                        self.sync_obs_overlay();
                                    }
                                    if let Some(ref err) = self.obs_error {
                                        draw_error_banner(ui, err, s);
                                    }
                                }
                            }
                        });
                });
            if let Some(ref win) = settings_win_resp {
                paint_glass_chrome(
                    &ctx.layer_painter(win.response.layer_id),
                    win.response.rect,
                    s.modal_rounding,
                    s,
                );
            }

            if changed {
                self.persist_config();
            }
            if !open {
                self.show_settings_modal = false;
            }
        }
    }
}

impl MultiChatApp {
    fn render_stats_view(&mut self, ui: &mut egui::Ui) {
        let tr = strings(self.settings.language);
        let s = spec_for(self.settings.ui_theme);
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr.stats_title)
                            .color(s.text_primary)
                            .size(20.0)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let has_msgs = !self.messages.is_empty();
                        if ui
                            .add_enabled(
                                has_msgs,
                                egui::Button::new(
                                    RichText::new(tr.btn_export_json)
                                        .color(s.text_primary)
                                        .size(12.0),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend)
                                .fill(s.bg_card)
                                .stroke(Stroke::new(1.0_f32, s.border_subtle))
                                .rounding(Rounding::same(s.button_rounding)),
                            )
                            .clicked()
                        {
                            match export_messages(&self.messages, ExportFormat::Json) {
                                Ok(path) => {
                                    self.export_feedback = Some((
                                        true,
                                        format!("{} {}", tr.export_saved_prefix, path.display()),
                                    ));
                                }
                                Err(e) => {
                                    self.export_feedback = Some((false, e));
                                }
                            }
                        }
                        if ui
                            .add_enabled(
                                has_msgs,
                                egui::Button::new(
                                    RichText::new(tr.btn_export_txt)
                                        .color(s.text_primary)
                                        .size(12.0),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend)
                                .fill(s.bg_card)
                                .stroke(Stroke::new(1.0_f32, s.border_subtle))
                                .rounding(Rounding::same(s.button_rounding)),
                            )
                            .clicked()
                        {
                            match export_messages(&self.messages, ExportFormat::Txt) {
                                Ok(path) => {
                                    self.export_feedback = Some((
                                        true,
                                        format!("{} {}", tr.export_saved_prefix, path.display()),
                                    ));
                                }
                                Err(e) => {
                                    self.export_feedback = Some((false, e));
                                }
                            }
                        }
                    });
                });
                if let Some((ok, ref msg)) = self.export_feedback {
                    ui.add_space(4.0);
                    if ok {
                        ui.label(RichText::new(msg).color(s.live_green).size(12.0));
                    } else {
                        draw_error_banner(ui, msg, s);
                    }
                }
                ui.add_space(12.0);

                let elapsed_mins =
                    (self.session_start.elapsed().as_secs_f64() / 60.0).max(1.0 / 60.0);
                let msgs_per_min = if self.total_messages_seen == 0 {
                    0.0
                } else {
                    (self.total_messages_seen as f64) / elapsed_mins
                };
                let donations_count = self.messages.iter().filter(|m| m.is_donation).count();

                let mut chatter_counts: HashMap<(Platform, String), (String, usize)> =
                    HashMap::new();
                for msg in &self.messages {
                    let key = (msg.platform, msg.author_name.to_lowercase());
                    let entry = chatter_counts
                        .entry(key)
                        .or_insert_with(|| (msg.author_name.clone(), 0));
                    entry.1 += 1;
                }
                let unique_chatters = chatter_counts.len();

                let stats_w = ui.available_width();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                    let card_w = ((stats_w - 30.0) / 4.0).max(140.0);
                    let kpis = [
                        (
                            tr.stats_total_msgs,
                            format!("{}", self.total_messages_seen),
                            s.accent,
                        ),
                        (
                            tr.stats_msgs_per_min,
                            format!("{msgs_per_min:.1}"),
                            s.accent_top,
                        ),
                        (
                            tr.stats_unique_chatters,
                            format!("{unique_chatters}"),
                            s.live_green,
                        ),
                        (tr.stats_donations, format!("{donations_count}"), s.warning),
                    ];
                    for (title, val, col) in kpis {
                        let resp = egui::Frame::none()
                            .fill(s.bg_card)
                            .rounding(Rounding::same(s.card_rounding))
                            .stroke(Stroke::new(1.0_f32, s.border_hairline))
                            .inner_margin(egui::Margin::symmetric(14.0, 12.0))
                            .show(ui, |ui| {
                                ui.set_width((card_w - 30.0).max(110.0));
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        draw_status_dot(ui, col, 6.5);
                                        ui.label(
                                            RichText::new(title).color(s.text_muted).size(11.5),
                                        );
                                    });
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(val)
                                            .color(s.text_primary)
                                            .monospace()
                                            .size(23.0)
                                            .strong(),
                                    );
                                });
                            });
                        let rect = resp.response.rect;
                        paint_glass_chrome(ui.painter(), rect, s.card_rounding, s);
                        let top_line = egui::Rect::from_min_max(
                            egui::pos2(rect.min.x + 12.0, rect.min.y),
                            egui::pos2(rect.max.x - 12.0, rect.min.y + 2.5),
                        );
                        ui.painter().rect_filled(top_line, Rounding::same(1.5), col);
                    }
                });

                ui.add_space(16.0);

                let tw_count = self.platform_msg_count(Platform::Twitch);
                let yt_count = self.platform_msg_count(Platform::YouTube);
                let kick_count = self.platform_msg_count(Platform::Kick);
                let buffered_total = (tw_count + yt_count + kick_count).max(1) as f32;

                let dist_resp = egui::Frame::none()
                    .fill(s.bg_card)
                    .rounding(Rounding::same(s.card_rounding))
                    .stroke(Stroke::new(1.0_f32, s.border_hairline))
                    .inner_margin(egui::Margin::same(14.0))
                    .show(ui, |ui| {
                        ui.set_width((stats_w - 30.0).max(200.0));
                        ui.label(
                            RichText::new(tr.stats_platform_dist)
                                .color(s.text_primary)
                                .size(13.5)
                                .strong(),
                        );
                        ui.add_space(10.0);

                        let bar_height = 10.0;
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), bar_height),
                            egui::Sense::hover(),
                        );
                        let painter = ui.painter();
                        painter.rect_filled(rect, Rounding::same(5.0), s.bg_input);

                        if tw_count + yt_count + kick_count > 0 {
                            let mut cursor_x = rect.min.x;
                            for (platform, count) in [
                                (Platform::Twitch, tw_count),
                                (Platform::YouTube, yt_count),
                                (Platform::Kick, kick_count),
                            ] {
                                if count == 0 {
                                    continue;
                                }
                                let seg_w = rect.width() * (count as f32 / buffered_total);
                                let seg_rect = egui::Rect::from_min_max(
                                    egui::pos2(cursor_x + 1.0, rect.min.y),
                                    egui::pos2(
                                        (cursor_x + seg_w - 1.0).min(rect.max.x),
                                        rect.max.y,
                                    ),
                                );
                                if seg_rect.width() > 0.0 {
                                    painter.rect_filled(
                                        seg_rect,
                                        Rounding::same(4.0),
                                        platform_color(platform),
                                    );
                                }
                                cursor_x += seg_w;
                            }
                        }

                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            for (name, platform, count) in [
                                ("Twitch", Platform::Twitch, tw_count),
                                ("YouTube", Platform::YouTube, yt_count),
                                ("Kick", Platform::Kick, kick_count),
                            ] {
                                let pct = if tw_count + yt_count + kick_count == 0 {
                                    0.0
                                } else {
                                    (count as f32 / buffered_total) * 100.0
                                };
                                draw_status_dot(ui, platform_color(platform), 7.0);
                                ui.label(
                                    RichText::new(format!("{name}: {count} ({pct:.0}%)"))
                                        .color(s.text_secondary)
                                        .size(12.0),
                                );
                                ui.add_space(14.0);
                            }
                        });
                    });
                paint_glass_chrome(ui.painter(), dist_resp.response.rect, s.card_rounding, s);

                ui.add_space(16.0);

                let mut top_chatters: Vec<(Platform, String, usize)> = chatter_counts
                    .into_iter()
                    .map(|((pf, _), (display, count))| (pf, display, count))
                    .collect();
                top_chatters.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
                top_chatters.truncate(5);

                if !top_chatters.is_empty() {
                    let max_chatter = top_chatters.first().map(|c| c.2).unwrap_or(1).max(1) as f32;
                    ui.label(
                        RichText::new(tr.stats_top_chatters)
                            .color(s.text_primary)
                            .size(14.0)
                            .strong(),
                    );
                    ui.add_space(8.0);
                    let top_resp = egui::Frame::none()
                        .fill(s.bg_card)
                        .rounding(Rounding::same(s.card_rounding))
                        .stroke(Stroke::new(1.0_f32, s.border_hairline))
                        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.set_width((stats_w - 26.0).max(200.0));
                            for (idx, (platform, name, count)) in top_chatters.iter().enumerate() {
                                if idx > 0 {
                                    ui.add_space(4.0);
                                }
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("#{}", idx + 1))
                                            .color(s.text_muted)
                                            .monospace()
                                            .size(11.5)
                                            .strong(),
                                    );
                                    draw_platform_badge(ui, *platform, 10.0, s);
                                    ui.label(
                                        RichText::new(name)
                                            .color(s.text_primary)
                                            .size(12.5)
                                            .strong(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let unit = if *count == 1 {
                                                tr.stats_msg_singular
                                            } else {
                                                tr.stats_msg_plural
                                            };
                                            ui.label(
                                                RichText::new(format!("{count} {unit}"))
                                                    .color(s.text_secondary)
                                                    .monospace()
                                                    .size(11.5),
                                            );
                                            let frac =
                                                (*count as f32 / max_chatter).clamp(0.08, 1.0);
                                            let bar_total = 72.0;
                                            let (bar_rect, _) = ui.allocate_exact_size(
                                                Vec2::new(bar_total, 5.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                bar_rect,
                                                Rounding::same(3.0),
                                                s.bg_input,
                                            );
                                            let fill_rect = egui::Rect::from_min_max(
                                                bar_rect.min,
                                                egui::pos2(
                                                    bar_rect.min.x + bar_total * frac,
                                                    bar_rect.max.y,
                                                ),
                                            );
                                            ui.painter().rect_filled(
                                                fill_rect,
                                                Rounding::same(3.0),
                                                platform_color(*platform),
                                            );
                                        },
                                    );
                                });
                            }
                        });
                    paint_glass_chrome(ui.painter(), top_resp.response.rect, s.card_rounding, s);
                    ui.add_space(16.0);
                }

                ui.label(
                    RichText::new(format!(
                        "{} ({})",
                        tr.stats_connected_streams,
                        self.streams.len()
                    ))
                    .color(s.text_primary)
                    .size(14.0)
                    .strong(),
                );
                ui.add_space(8.0);
                if !self.streams.is_empty() {
                    let streams_resp = egui::Frame::none()
                        .fill(s.bg_card)
                        .rounding(Rounding::same(s.card_rounding))
                        .stroke(Stroke::new(1.0_f32, s.border_hairline))
                        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.set_width((stats_w - 26.0).max(200.0));
                            for (idx, st) in self.streams.iter().enumerate() {
                                if idx > 0 {
                                    ui.add_space(5.0);
                                }
                                let (status_col, status_word) = match st.status {
                                    StreamStatus::Connected => {
                                        (s.live_green, tr.status_connected.to_string())
                                    }
                                    StreamStatus::Connecting => {
                                        (s.warning, tr.status_connecting.to_string())
                                    }
                                    StreamStatus::Error(ref e) => (
                                        s.danger,
                                        format!(
                                            "{} {}",
                                            tr.status_error_prefix,
                                            truncate_inline_error(e, 48)
                                        ),
                                    ),
                                    StreamStatus::Disconnected => {
                                        (s.text_muted, tr.status_disconnected.to_string())
                                    }
                                };
                                ui.horizontal(|ui| {
                                    draw_status_dot(ui, status_col, 6.5);
                                    draw_platform_badge(ui, st.platform, 10.0, s);
                                    ui.label(
                                        RichText::new(&st.channel_name)
                                            .color(s.text_primary)
                                            .size(12.5)
                                            .strong(),
                                    );
                                    let status_resp = ui.label(
                                        RichText::new(&status_word)
                                            .color(status_col)
                                            .size(11.5)
                                            .strong(),
                                    );
                                    if let StreamStatus::Error(ref e) = st.status {
                                        status_resp.on_hover_text(e);
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&st.url)
                                                .color(s.text_muted)
                                                .monospace()
                                                .size(11.5),
                                        )
                                        .truncate(),
                                    );
                                });
                            }
                        });
                    paint_glass_chrome(
                        ui.painter(),
                        streams_resp.response.rect,
                        s.card_rounding,
                        s,
                    );
                }
            });
    }
}

fn theme_display_name(theme: UiTheme) -> &'static str {
    match theme {
        UiTheme::NeonViolet => "Neon Violet",
        UiTheme::MidnightSlate => "Midnight Slate",
        UiTheme::CyberEmerald => "Cyber Emerald",
        UiTheme::HighContrast => "High Contrast",
        UiTheme::FrutigerAero => "Frutiger Aero",
        UiTheme::FrutigerAquaNight => "Aqua Night",
        UiTheme::FrostedAurora => "Frosted Aurora",
    }
}

fn draw_icon_button(ui: &mut egui::Ui, icon: NavIcon, tooltip: &str, s: ThemeSpec) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
    let bg = if resp.hovered() {
        s.bg_hover
    } else {
        s.bg_card
    };
    ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(6.0),
        Stroke::new(1.0_f32, s.border_hairline),
    );
    paint_vector_icon(
        ui.painter(),
        rect,
        icon,
        if resp.hovered() {
            s.text_primary
        } else {
            s.text_muted
        },
    );
    if resp.has_focus() {
        paint_focus_ring(ui.painter(), rect, 6.0, s);
    }
    resp.on_hover_text(tooltip).clicked()
}

fn draw_modal_header(ui: &mut egui::Ui, title: &str, s: ThemeSpec) -> bool {
    let mut closed = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .color(s.text_primary)
                .size(16.0)
                .strong(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("×").color(s.text_muted).size(15.0))
                        .fill(s.bg_card)
                        .stroke(Stroke::new(1.0_f32, s.border_hairline))
                        .rounding(Rounding::same(6.0))
                        .min_size(Vec2::splat(24.0)),
                )
                .clicked()
            {
                closed = true;
            }
        });
    });
    ui.add_space(8.0);
    ui.separator();
    closed
}

fn draw_sidebar_nav_item(
    ui: &mut egui::Ui,
    icon: NavIcon,
    label: &str,
    active: bool,
    compact: bool,
    s: ThemeSpec,
) -> bool {
    let desired = Vec2::new(ui.available_width(), 36.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    let r = s.button_rounding.max(8.0);
    let bg = if active {
        if s.style == SurfaceStyle::FrutigerAero {
            s.accent
        } else {
            s.accent_soft
        }
    } else if resp.hovered() {
        s.bg_hover
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, Rounding::same(r), bg);
        if active && s.style == SurfaceStyle::FrutigerAero {
            let gloss = egui::Rect::from_min_max(
                egui::pos2(rect.min.x + 3.0, rect.min.y + 1.5),
                egui::pos2(rect.max.x - 3.0, rect.min.y + rect.height() * 0.50),
            );
            crate::theme::paint_vertical_gradient(
                ui.painter(),
                gloss,
                Color32::from_rgba_unmultiplied(255, 255, 255, 108),
                Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            );
        }
    }
    if active {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(r),
            Stroke::new(
                1.0_f32,
                if s.style == SurfaceStyle::FrutigerAero {
                    s.accent_bottom
                } else {
                    s.border_subtle
                },
            ),
        );
        if s.style != SurfaceStyle::FrutigerAero {
            let indicator = egui::Rect::from_min_max(
                egui::pos2(rect.min.x + 3.0, rect.min.y + 8.0),
                egui::pos2(rect.min.x + 6.0, rect.max.y - 8.0),
            );
            ui.painter()
                .rect_filled(indicator, Rounding::same(2.0), s.accent);
        }
    }
    let fg_color = if active && s.style == SurfaceStyle::FrutigerAero {
        s.accent_text
    } else if active || resp.hovered() {
        s.text_primary
    } else {
        s.text_muted
    };

    if compact {
        paint_vector_icon(ui.painter(), rect, icon, fg_color);
        if resp.has_focus() {
            paint_focus_ring(ui.painter(), rect, r, s);
        }
        return resp.on_hover_text(label).clicked();
    }

    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.min.x + 21.0, rect.center().y),
        Vec2::splat(18.0),
    );
    paint_vector_icon(ui.painter(), icon_rect, icon, fg_color);
    ui.painter().text(
        egui::pos2(rect.min.x + 36.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.0),
        fg_color,
    );
    if resp.has_focus() {
        paint_focus_ring(ui.painter(), rect, r, s);
    }
    resp.clicked()
}

fn looks_like_stream_url(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    lower.contains("://")
        || lower.contains("twitch.tv/")
        || lower.contains("youtube.com/")
        || lower.contains("youtu.be/")
        || lower.contains("kick.com/")
}

fn truncate_inline_error(msg: &str, max_chars: usize) -> String {
    let mut chars = msg.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn draw_status_dot(ui: &mut egui::Ui, color: Color32, diameter: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), diameter * 0.5, color);
    response
}

fn load_app_icon_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("app_icon", color_img, TextureOptions::LINEAR))
}

fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("multichat-viewer-rust").join("config.json"))
}

fn sanitize_loaded_state(mut state: PersistedState) -> PersistedState {
    let s = &mut state.settings;
    s.opacity = if s.opacity.is_finite() {
        s.opacity.clamp(0.2, 1.0)
    } else {
        1.0
    };
    s.tts_rate = if s.tts_rate.is_finite() {
        s.tts_rate.clamp(0.5, 2.0)
    } else {
        1.0
    };
    s.tts_volume = if s.tts_volume.is_finite() {
        s.tts_volume.clamp(0.0, 1.0)
    } else {
        1.0
    };
    s.font_size = if s.font_size.is_finite() {
        s.font_size.clamp(11.0, 24.0)
    } else {
        14.0
    };
    s.obs_overlay_port = s.obs_overlay_port.max(1024);
    s.obs_overlay_fade_secs = s.obs_overlay_fade_secs.min(300);
    s.obs_overlay_font_size = s.obs_overlay_font_size.clamp(12, 32);
    state.saved_streams.truncate(MAX_SAVED_STREAMS);
    state
}

fn load_state() -> PersistedState {
    if let Some(path) = config_path() {
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(state) = serde_json::from_str::<PersistedState>(&text) {
                return sanitize_loaded_state(state);
            }
        }
    }
    PersistedState::default()
}

fn save_state(state: &PersistedState) {
    if let Some(path) = config_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let tmp_path = path.with_extension("json.tmp");
            if fs::write(&tmp_path, &json).is_ok() && fs::rename(&tmp_path, &path).is_err() {
                let _ = fs::write(&path, &json);
                let _ = fs::remove_file(&tmp_path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_url_like_inputs_and_truncates_unicode_errors_safely() {
        assert!(looks_like_stream_url("https://twitch.tv/directory"));
        assert!(looks_like_stream_url("kick.com/"));
        assert!(!looks_like_stream_url("hello chat"));
        assert_eq!(truncate_inline_error("ok", 10), "ok");
        assert_eq!(truncate_inline_error("conexión fallida", 8), "conexión…");
    }
}
