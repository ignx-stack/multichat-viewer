mod chat;
mod config;
mod demo;
mod events;
mod modals;
mod stats;
mod widgets;

use config::{load_state, save_state};
use eframe::egui::{
    self, Color32, RichText, Rounding, Stroke, TextureHandle, TextureOptions, Vec2, ViewportCommand,
};
use events::EventsFilter;
use std::collections::HashMap;
use std::time::Instant;
use tokio::sync::{mpsc, watch};
use widgets::{
    draw_icon_button, draw_sidebar_nav_item, draw_status_dot, load_app_icon_texture,
    looks_like_stream_url, theme_display_name, truncate_inline_error,
};

use crate::emotes::EmoteStore;
use crate::i18n::strings;
use crate::obs_overlay::ObsOverlayHandle;
use crate::services::spawn_service;
use crate::sound_worker::{SoundAlertKind, SoundWorker};
use crate::theme::{
    apply_visuals, draw_error_banner, draw_platform_badge, paint_focus_ring, paint_glass_chrome,
    paint_vector_icon, spec_for, styled_primary_button, styled_secondary_button, BackdropCache,
    NavIcon, SurfaceStyle, GOLD_ACCENT, LIVE_RED,
};
use crate::tts_worker::TtsWorker;
use crate::types::{
    AppEvent, AppSettings, ChatMessage, ConnectedStream, Language, PersistedState, Platform,
    StreamPreset, StreamStatus, UiTheme,
};
use crate::utils::{parse_stream_url, platform_color};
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
    Events,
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
    sound: SoundWorker,
    obs_overlay: Option<ObsOverlayHandle>,
    obs_error: Option<String>,

    active_tab: ActiveTab,
    events_filter: EventsFilter,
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
        let sound = SoundWorker::spawn();
        sound.set_volume(persisted.settings.sound_alert_volume);
        sound.set_cooldown_secs(persisted.settings.sound_alert_cooldown_secs);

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
            sound,
            obs_overlay: None,
            obs_error: None,
            active_tab: if launch.start_stats {
                ActiveTab::Stats
            } else {
                ActiveTab::Chat
            },
            events_filter: EventsFilter::All,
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
                    if self.settings.sound_alerts_enabled {
                        if msg.is_donation && self.settings.sound_alert_donations {
                            self.sound.trigger(SoundAlertKind::Donation, false);
                        } else if self.settings.sound_alert_highlights && self.is_highlighted(&msg)
                        {
                            self.sound.trigger(SoundAlertKind::Highlight, false);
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
                let event_count = self.event_count();
                let events_label = if event_count > 0 && !sidebar_compact {
                    format!("{} ({event_count})", tr.nav_events)
                } else {
                    tr.nav_events.to_string()
                };
                if draw_sidebar_nav_item(
                    ui,
                    NavIcon::Events,
                    &events_label,
                    self.active_tab == ActiveTab::Events && !self.show_settings_modal,
                    sidebar_compact,
                    s,
                ) {
                    self.active_tab = ActiveTab::Events;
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
                            RichText::new("Twitch · YouTube · Kick · TikTok")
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

                            for platform in [
                                Platform::TikTok,
                                Platform::Kick,
                                Platform::YouTube,
                                Platform::Twitch,
                            ] {
                                let count = self.platform_msg_count(platform);
                                // Keep header uncluttered: always show TW/YT/K, show TT when active or with messages.
                                if platform == Platform::TikTok
                                    && count == 0
                                    && !self.streams.iter().any(|st| st.platform == platform)
                                    && self.platform_filter != Some(platform)
                                {
                                    continue;
                                }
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

                        for platform in [
                            Platform::Twitch,
                            Platform::YouTube,
                            Platform::Kick,
                            Platform::TikTok,
                        ] {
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
            .show(ctx, |ui| match self.active_tab {
                ActiveTab::Stats => {
                    self.render_stats_view(ui);
                }
                ActiveTab::Events => {
                    self.render_events_view(ctx, ui, tr, s);
                }
                ActiveTab::Chat => {
                    self.render_chat_view(ctx, ui, tr, s);
                }
            });

        self.render_modals(ctx, tr, s);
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
