use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;
use eframe::egui::{
    self, Color32, RichText, Rounding, Stroke, TextureHandle, TextureOptions, Vec2, ViewportCommand,
};
use tokio::sync::{mpsc, watch};

use crate::emotes::{spawn_emote_download, EmoteStore};
use crate::services::spawn_service;
use crate::tts_worker::TtsWorker;
use crate::types::{
    AppEvent, AppSettings, ChatMessage, ConnectedStream, MessageToken, PersistedState, Platform,
    StreamStatus,
};
use crate::utils::{parse_hex_color, parse_stream_url, platform_color};
use crate::window_opacity::set_window_opacity;

const MAX_MESSAGES: usize = 1000;
const MAX_EMOTE_CACHE: usize = 512;

const BG_DARK: Color32 = Color32::from_rgb(0x0D, 0x0B, 0x18);
const BG_SIDEBAR: Color32 = Color32::from_rgb(0x15, 0x12, 0x26);
const BG_CARD: Color32 = Color32::from_rgb(0x1B, 0x17, 0x30);
const BG_INPUT: Color32 = Color32::from_rgb(0x16, 0x13, 0x28);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x2D, 0x26, 0x4B);
const ACCENT_VIOLET: Color32 = Color32::from_rgb(0x7C, 0x3A, 0xED);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF5, 0xF3, 0xFF);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x9E, 0x97, 0xB8);
const LIVE_GREEN: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
const LIVE_RED: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Chat,
    Stats,
}

enum EmoteCacheEntry {
    Loading,
    Loaded(TextureHandle),
    Failed,
}

pub struct MultiChatApp {
    messages: Vec<ChatMessage>,
    streams: Vec<ConnectedStream>,
    cancels: HashMap<String, watch::Sender<bool>>,
    saved_streams: Vec<String>,
    settings: AppSettings,
    rx: mpsc::UnboundedReceiver<AppEvent>,
    tx: mpsc::UnboundedSender<AppEvent>,
    emotes: EmoteStore,
    emote_cache: HashMap<String, EmoteCacheEntry>,
    tts: TtsWorker,

    active_tab: ActiveTab,
    platform_filter: Option<Platform>,
    quick_input: String,
    search_filter: String,
    show_add_modal: bool,
    add_url_input: String,
    add_error: Option<String>,
    show_settings_modal: bool,
    auto_scroll: bool,
    initialized: bool,
    pending_opacity_apply: bool,
    session_start: Instant,
    app_icon_tex: Option<TextureHandle>,
}

impl MultiChatApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let persisted = load_state();
        let emotes = EmoteStore::new();
        let tts = TtsWorker::spawn();

        let emotes_clone = emotes.clone();
        tokio::spawn(async move {
            emotes_clone.load_global_emotes().await;
        });

        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = BG_SIDEBAR;
        visuals.panel_fill = BG_DARK;
        visuals.extreme_bg_color = BG_INPUT;
        visuals.widgets.noninteractive.bg_fill = BG_CARD;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
        visuals.widgets.inactive.bg_fill = BG_CARD;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
        visuals.widgets.inactive.rounding = Rounding::same(8.0);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x28, 0x22, 0x45);
        visuals.widgets.hovered.rounding = Rounding::same(8.0);
        visuals.widgets.active.bg_fill = ACCENT_VIOLET;
        visuals.widgets.active.rounding = Rounding::same(8.0);
        visuals.selection.bg_fill = ACCENT_VIOLET;
        cc.egui_ctx.set_visuals(visuals);

        let app_icon_tex = load_app_icon_texture(&cc.egui_ctx);

        Self {
            messages: Vec::new(),
            streams: Vec::new(),
            cancels: HashMap::new(),
            saved_streams: persisted.saved_streams,
            settings: persisted.settings,
            rx,
            tx,
            emotes,
            emote_cache: HashMap::new(),
            tts,
            active_tab: ActiveTab::Chat,
            platform_filter: None,
            quick_input: String::new(),
            search_filter: String::new(),
            show_add_modal: false,
            add_url_input: String::new(),
            add_error: None,
            show_settings_modal: false,
            auto_scroll: true,
            initialized: false,
            pending_opacity_apply: true,
            session_start: Instant::now(),
            app_icon_tex,
        }
    }

    fn connect_stream(&mut self, url: &str, ctx: &egui::Context) -> Result<(), String> {
        let parsed =
            parse_stream_url(url).ok_or_else(|| "No se pudo interpretar la URL del stream".to_string())?;
        let id = format!("{}:{}", parsed.platform.as_str(), parsed.channel);

        if self.streams.iter().any(|s| s.id == id) {
            return Err(format!("Ya estás conectado a {}", parsed.channel));
        }

        let stream = ConnectedStream {
            id: id.clone(),
            platform: parsed.platform,
            channel_name: parsed.channel.clone(),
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
        save_state(&PersistedState {
            settings: self.settings.clone(),
            saved_streams: self.saved_streams.clone(),
        });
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
                    if self.settings.tts_enabled {
                        let should_read = !self.settings.tts_donations_only || msg.is_donation;
                        if should_read {
                            let action = msg.donation_text.as_deref().unwrap_or("dice");
                            let text = if msg.raw_text.is_empty() {
                                format!("{} {}", msg.author_name, action)
                            } else {
                                format!("{} {} {}", msg.author_name, action, msg.raw_text)
                            };
                            self.tts.speak(text);
                        }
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
                AppEvent::EmoteImageLoaded { url, image } => {
                    if self.emote_cache.len() >= MAX_EMOTE_CACHE {
                        self.emote_cache
                            .retain(|_, v| !matches!(v, EmoteCacheEntry::Failed));
                        if self.emote_cache.len() >= MAX_EMOTE_CACHE {
                            self.emote_cache.clear();
                        }
                    }
                    let entry = match image {
                        Some(img) => {
                            let tex = ctx.load_texture(url.clone(), img, TextureOptions::LINEAR);
                            EmoteCacheEntry::Loaded(tex)
                        }
                        None => EmoteCacheEntry::Failed,
                    };
                    self.emote_cache.insert(url, entry);
                }
            }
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
            if self.settings.always_on_top {
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            }
            let urls = self.saved_streams.clone();
            for url in urls {
                let _ = self.connect_stream(&url, ctx);
            }
        }

        if self.pending_opacity_apply {
            self.pending_opacity_apply = false;
            set_window_opacity(frame, self.settings.opacity);
        }

        self.drain_events(ctx);

        ctx.request_repaint_after(std::time::Duration::from_secs(1));

        egui::SidePanel::left("neon_sidebar")
            .exact_width(188.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(BG_SIDEBAR)
                    .inner_margin(egui::Margin::symmetric(14.0, 18.0))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    if let Some(ref tex) = self.app_icon_tex {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::splat(64.0))
                                .rounding(Rounding::same(16.0)),
                        );
                    }
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("MultiChat")
                            .color(TEXT_PRIMARY)
                            .size(20.0)
                            .strong(),
                    );
                });

                ui.add_space(24.0);

                let chat_active = self.active_tab == ActiveTab::Chat;
                let chat_btn = egui::Button::new(
                    RichText::new("Multistream Chat")
                        .color(if chat_active { TEXT_PRIMARY } else { TEXT_MUTED })
                        .size(13.5)
                        .strong(),
                )
                .fill(if chat_active { ACCENT_VIOLET } else { Color32::TRANSPARENT })
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(12.0))
                .min_size(Vec2::new(ui.available_width(), 44.0));

                if ui.add(chat_btn).clicked() {
                    self.active_tab = ActiveTab::Chat;
                }

                ui.add_space(8.0);

                let stats_active = self.active_tab == ActiveTab::Stats;
                let stats_btn = egui::Button::new(
                    RichText::new("Estadísticas")
                        .color(if stats_active { TEXT_PRIMARY } else { TEXT_MUTED })
                        .size(13.5),
                )
                .fill(if stats_active { ACCENT_VIOLET } else { Color32::TRANSPARENT })
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(12.0))
                .min_size(Vec2::new(ui.available_width(), 38.0));

                if ui.add(stats_btn).clicked() {
                    self.active_tab = ActiveTab::Stats;
                }

                ui.add_space(6.0);

                let cfg_btn = egui::Button::new(
                    RichText::new("Configuración")
                        .color(TEXT_MUTED)
                        .size(13.5),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(12.0))
                .min_size(Vec2::new(ui.available_width(), 38.0));

                if ui.add(cfg_btn).clicked() {
                    self.show_settings_modal = true;
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    let any_connected = self
                        .streams
                        .iter()
                        .any(|s| s.status == StreamStatus::Connected);
                    let dot_color = if any_connected { LIVE_GREEN } else { TEXT_MUTED };
                    let status_text = if any_connected { "En vivo" } else { "En espera" };

                    egui::Frame::none()
                        .fill(BG_CARD)
                        .rounding(Rounding::same(12.0))
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("●").color(dot_color).size(12.0));
                                ui.label(
                                    RichText::new(status_text)
                                        .color(TEXT_PRIMARY)
                                        .size(13.5)
                                        .strong(),
                                );
                            });
                            ui.label(
                                RichText::new(self.format_elapsed())
                                    .color(TEXT_MUTED)
                                    .size(12.5),
                            );
                        });
                });
            });

        egui::TopBottomPanel::top("neon_header")
            .frame(
                egui::Frame::none()
                    .fill(BG_DARK)
                    .inner_margin(egui::Margin::symmetric(16.0, 12.0))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("●").color(LIVE_RED).size(14.0));
                            ui.label(
                                RichText::new("Multistream en vivo")
                                    .color(TEXT_PRIMARY)
                                    .size(18.0)
                                    .strong(),
                            );
                        });
                        ui.label(
                            RichText::new("Twitch + YouTube + Kick")
                                .color(TEXT_MUTED)
                                .size(12.0),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Añadir")
                                        .color(TEXT_PRIMARY)
                                        .size(12.5)
                                        .strong(),
                                )
                                .fill(ACCENT_VIOLET)
                                .rounding(Rounding::same(10.0)),
                            )
                            .clicked()
                        {
                            self.add_error = None;
                            self.show_add_modal = true;
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Limpiar").color(TEXT_MUTED).size(12.5),
                                )
                                .fill(BG_CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .rounding(Rounding::same(10.0)),
                            )
                            .clicked()
                        {
                            self.messages.clear();
                        }

                        ui.add_space(10.0);

                        for platform in [Platform::Kick, Platform::YouTube, Platform::Twitch] {
                            let count = self.platform_msg_count(platform);
                            let p_col = platform_color(platform);
                            ui.vertical(|ui| {
                                ui.set_width(38.0);
                                ui.vertical_centered(|ui| {
                                    egui::Frame::none()
                                        .fill(p_col)
                                        .rounding(Rounding::same(6.0))
                                        .inner_margin(egui::Margin::symmetric(5.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(platform.short_label())
                                                    .color(if platform == Platform::Kick {
                                                        Color32::BLACK
                                                    } else {
                                                        Color32::WHITE
                                                    })
                                                    .size(10.5)
                                                    .strong(),
                                            );
                                        });
                                    ui.label(
                                        RichText::new(format!("{count}"))
                                            .color(TEXT_PRIMARY)
                                            .size(11.0)
                                            .strong(),
                                    );
                                });
                            });
                        }
                    });
                });

                if !self.streams.is_empty() {
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut to_disconnect: Option<String> = None;
                        let mut to_reconnect: Option<String> = None;
                        for stream in &self.streams {
                            let p_color = platform_color(stream.platform);
                            let status_color = match stream.status {
                                StreamStatus::Connected => LIVE_GREEN,
                                StreamStatus::Connecting => Color32::from_rgb(0xEA, 0xB3, 0x08),
                                StreamStatus::Error(_) => LIVE_RED,
                                StreamStatus::Disconnected => TEXT_MUTED,
                            };

                            egui::Frame::none()
                                .fill(BG_CARD)
                                .rounding(Rounding::same(10.0))
                                .stroke(Stroke::new(1.0_f32, p_color))
                                .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(stream.platform.short_label())
                                                .color(p_color)
                                                .strong()
                                                .size(10.5),
                                        );
                                        let resp = ui.label(
                                            RichText::new("●").color(status_color).size(9.5),
                                        );
                                        if let StreamStatus::Error(ref e) = stream.status {
                                            resp.on_hover_text(e);
                                        }
                                        ui.label(
                                            RichText::new(&stream.channel_name)
                                                .color(TEXT_PRIMARY)
                                                .size(11.5),
                                        );
                                        if matches!(
                                            stream.status,
                                            StreamStatus::Error(_) | StreamStatus::Disconnected
                                        ) && ui
                                            .small_button(
                                                RichText::new("Reintentar")
                                                    .color(Color32::from_rgb(0xFB, 0xBF, 0x24))
                                                    .size(10.5),
                                            )
                                            .clicked()
                                        {
                                            to_reconnect = Some(stream.id.clone());
                                        }
                                        if ui
                                            .small_button(RichText::new("×").color(TEXT_MUTED))
                                            .clicked()
                                        {
                                            to_disconnect = Some(stream.id.clone());
                                        }
                                    });
                                });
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

        egui::TopBottomPanel::bottom("neon_bottom_bar")
            .frame(
                egui::Frame::none()
                    .fill(BG_DARK)
                    .inner_margin(egui::Margin::symmetric(16.0, 10.0))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let all_selected = self.platform_filter.is_none();
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Todos")
                                    .color(if all_selected { TEXT_PRIMARY } else { TEXT_MUTED })
                                    .size(12.5)
                                    .strong(),
                            )
                            .fill(if all_selected { ACCENT_VIOLET } else { BG_CARD })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if all_selected {
                                    ACCENT_VIOLET
                                } else {
                                    BORDER_SUBTLE
                                },
                            ))
                            .rounding(Rounding::same(10.0))
                            .min_size(Vec2::new(66.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.platform_filter = None;
                    }

                    for platform in [Platform::Twitch, Platform::YouTube, Platform::Kick] {
                        let selected = self.platform_filter == Some(platform);
                        let p_col = platform_color(platform);
                        let label_col = if selected {
                            if platform == Platform::Kick {
                                Color32::BLACK
                            } else {
                                Color32::WHITE
                            }
                        } else {
                            p_col
                        };

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(platform.short_label())
                                        .color(label_col)
                                        .size(12.0)
                                        .strong(),
                                )
                                .fill(if selected { p_col } else { BG_CARD })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if selected { p_col } else { BORDER_SUBTLE },
                                ))
                                .rounding(Rounding::same(10.0))
                                .min_size(Vec2::new(44.0, 30.0)),
                            )
                            .clicked()
                        {
                            self.platform_filter = if selected { None } else { Some(platform) };
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let scroll_label = if self.auto_scroll {
                            "Auto-scroll"
                        } else {
                            "Pausado"
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(scroll_label)
                                        .color(if self.auto_scroll {
                                            LIVE_GREEN
                                        } else {
                                            TEXT_MUTED
                                        })
                                        .size(11.5),
                                )
                                .fill(BG_CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            self.auto_scroll = !self.auto_scroll;
                        }
                    });
                });

                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    let input_width = (ui.available_width() - 52.0).max(120.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.quick_input)
                            .hint_text("Filtrar mensajes o pegar URL de stream...")
                            .desired_width(input_width)
                            .margin(egui::Margin::symmetric(12.0, 8.0)),
                    );

                    let enter =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    let send_clicked = ui
                        .add(
                            egui::Button::new(RichText::new(">").color(Color32::WHITE).size(15.0).strong())
                                .fill(ACCENT_VIOLET)
                                .rounding(Rounding::same(10.0))
                                .min_size(Vec2::new(42.0, 34.0)),
                        )
                        .clicked();

                    if send_clicked || enter {
                        let txt = self.quick_input.trim().to_string();
                        if txt.is_empty() {
                            self.search_filter.clear();
                        } else if parse_stream_url(&txt).is_some() {
                            if self.connect_stream(&txt, ctx).is_ok() {
                                self.quick_input.clear();
                            }
                        } else {
                            self.search_filter = txt.to_lowercase();
                        }
                    }

                    if !self.search_filter.is_empty() && self.quick_input.is_empty() {
                        self.search_filter.clear();
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_DARK)
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
            )
            .show(ctx, |ui| {
                if self.active_tab == ActiveTab::Stats {
                    self.render_stats_view(ui);
                    return;
                }

                if self.streams.is_empty() && self.messages.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.25);
                        if let Some(ref tex) = self.app_icon_tex {
                            ui.add(
                                egui::Image::new(tex)
                                    .fit_to_exact_size(Vec2::splat(78.0))
                                    .rounding(Rounding::same(18.0)),
                            );
                            ui.add_space(12.0);
                        }
                        ui.label(
                            RichText::new("MultiChat en vivo")
                                .color(TEXT_PRIMARY)
                                .size(24.0)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Conecta Twitch, YouTube o Kick en un solo panel.")
                                .color(TEXT_MUTED)
                                .size(14.0),
                        );
                        ui.add_space(18.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ Añadir tu primer stream")
                                        .color(Color32::WHITE)
                                        .size(14.0)
                                        .strong(),
                                )
                                .fill(ACCENT_VIOLET)
                                .rounding(Rounding::same(12.0))
                                .min_size(Vec2::new(220.0, 40.0)),
                            )
                            .clicked()
                        {
                            self.show_add_modal = true;
                        }
                    });
                    return;
                }

                let font_size = self.settings.font_size;
                let emote_size = (font_size * 1.55).max(18.0);
                let mut urls_to_fetch: Vec<String> = Vec::new();

                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .stick_to_bottom(self.auto_scroll)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;

                        for msg in &self.messages {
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
                                Color32::from_rgba_unmultiplied(0xCA, 0x8A, 0x04, 48)
                            } else if highlighted {
                                Color32::from_rgba_unmultiplied(0x7C, 0x3A, 0xED, 52)
                            } else {
                                BG_CARD
                            };
                            let row_stroke = if msg.is_donation {
                                Stroke::new(1.0_f32, Color32::from_rgb(0xCA, 0x8A, 0x04))
                            } else if highlighted {
                                Stroke::new(1.0_f32, ACCENT_VIOLET)
                            } else {
                                Stroke::new(1.0_f32, BORDER_SUBTLE)
                            };

                            egui::Frame::none()
                                .fill(row_fill)
                                .rounding(Rounding::same(10.0))
                                .stroke(row_stroke)
                                .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());

                                    if let Some(ref reply) = msg.reply_to {
                                        ui.label(
                                            RichText::new(format!("↪ @{}: {}", reply.user, reply.text))
                                                .color(TEXT_MUTED)
                                                .size((font_size - 2.5).max(10.0)),
                                        );
                                    }

                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;

                                        let p_col = platform_color(msg.platform);
                                        egui::Frame::none()
                                            .fill(p_col)
                                            .rounding(Rounding::same(6.0))
                                            .inner_margin(egui::Margin::symmetric(5.0, 1.5))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(msg.platform.short_label())
                                                        .color(if msg.platform == Platform::Kick {
                                                            Color32::BLACK
                                                        } else {
                                                            Color32::WHITE
                                                        })
                                                        .strong()
                                                        .size((font_size - 3.5).max(9.5)),
                                                );
                                            });

                                        if self.settings.show_timestamps {
                                            ui.label(
                                                RichText::new(
                                                    msg.timestamp.format("%H:%M").to_string(),
                                                )
                                                .color(TEXT_MUTED)
                                                .size((font_size - 2.5).max(10.0)),
                                            );
                                        }

                                        if msg.is_owner {
                                            ui.label(
                                                RichText::new("[HOST]")
                                                    .color(Color32::from_rgb(0xFB, 0xBF, 0x24))
                                                    .strong()
                                                    .size((font_size - 3.0).max(9.5)),
                                            );
                                        } else if msg.is_moderator {
                                            ui.label(
                                                RichText::new("[MOD]")
                                                    .color(LIVE_GREEN)
                                                    .strong()
                                                    .size((font_size - 3.0).max(9.5)),
                                            );
                                        }

                                        let author_col = parse_hex_color(&msg.author_color);
                                        ui.label(
                                            RichText::new(&msg.author_name)
                                                .color(author_col)
                                                .strong()
                                                .size(font_size),
                                        );

                                        if let Some(ref don) = msg.donation_text {
                                            ui.label(
                                                RichText::new(format!("({don})"))
                                                    .color(Color32::from_rgb(0xFB, 0xBF, 0x24))
                                                    .italics()
                                                    .size(font_size),
                                            );
                                        }

                                        if msg.tokens.is_empty() && !msg.raw_text.is_empty() {
                                            ui.label(
                                                RichText::new(&msg.raw_text)
                                                    .color(TEXT_PRIMARY)
                                                    .size(font_size),
                                            );
                                        } else {
                                            for token in &msg.tokens {
                                                match token {
                                                    MessageToken::Text(t) => {
                                                        ui.label(
                                                            RichText::new(t)
                                                                .color(TEXT_PRIMARY)
                                                                .size(font_size),
                                                        );
                                                    }
                                                    MessageToken::Emote(emote) => {
                                                        match self.emote_cache.get(&emote.url) {
                                                            Some(EmoteCacheEntry::Loaded(tex)) => {
                                                                let resp = ui.add(
                                                                    egui::Image::new(tex)
                                                                        .fit_to_exact_size(
                                                                            Vec2::splat(emote_size),
                                                                        ),
                                                                );
                                                                resp.on_hover_text(&emote.name);
                                                            }
                                                            Some(EmoteCacheEntry::Loading) => {
                                                                ui.label(
                                                                    RichText::new(&emote.name)
                                                                        .color(TEXT_MUTED)
                                                                        .size(font_size),
                                                                );
                                                            }
                                                            Some(EmoteCacheEntry::Failed) => {
                                                                ui.label(
                                                                    RichText::new(&emote.name)
                                                                        .color(TEXT_PRIMARY)
                                                                        .size(font_size),
                                                                );
                                                            }
                                                            None => {
                                                                urls_to_fetch
                                                                    .push(emote.url.clone());
                                                                ui.label(
                                                                    RichText::new(&emote.name)
                                                                        .color(TEXT_MUTED)
                                                                        .size(font_size),
                                                                );
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    });
                                });
                        }
                    });

                for url in urls_to_fetch {
                    if !self.emote_cache.contains_key(&url) {
                        self.emote_cache
                            .insert(url.clone(), EmoteCacheEntry::Loading);
                        spawn_emote_download(url, self.tx.clone(), ctx.clone());
                    }
                }
            });

        if self.show_add_modal {
            let mut open = true;
            egui::Window::new("Añadir Stream")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(360.0);
                    ui.label("Pega un canal/URL de Twitch, YouTube o Kick:");
                    ui.add_space(6.0);

                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.add_url_input)
                            .hint_text("ej. twitch.tv/ibai, kick.com/xqc, youtube.com/watch?v=...")
                            .desired_width(f32::INFINITY),
                    );

                    let enter_pressed =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    if let Some(ref err) = self.add_error {
                        ui.add_space(4.0);
                        ui.label(RichText::new(err).color(LIVE_RED));
                    }

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let connect_clicked = ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Conectar").color(Color32::WHITE).strong(),
                                )
                                .fill(ACCENT_VIOLET),
                            )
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
                        if ui.button("Cancelar").clicked() {
                            self.show_add_modal = false;
                            self.add_error = None;
                        }
                    });
                });
            if !open {
                self.show_add_modal = false;
            }
        }

        if self.show_settings_modal {
            let mut open = true;
            let mut changed = false;
            egui::Window::new("Configuración")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(340.0);

                    if ui
                        .checkbox(&mut self.settings.always_on_top, "Siempre visible encima")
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

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("Opacidad de ventana:");
                        if ui
                            .add(
                                egui::Slider::new(&mut self.settings.opacity, 0.2..=1.0)
                                    .step_by(0.05),
                            )
                            .changed()
                        {
                            self.pending_opacity_apply = true;
                            changed = true;
                        }
                    });

                    ui.separator();

                    if ui
                        .checkbox(&mut self.settings.tts_enabled, "Activar TTS (Voz)")
                        .changed()
                    {
                        changed = true;
                    }
                    ui.add_enabled_ui(self.settings.tts_enabled, |ui| {
                        if ui
                            .checkbox(
                                &mut self.settings.tts_donations_only,
                                "Solo donaciones/subs",
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    });

                    ui.separator();

                    if ui
                        .checkbox(&mut self.settings.show_timestamps, "Mostrar hora")
                        .changed()
                    {
                        changed = true;
                    }

                    if ui
                        .checkbox(
                            &mut self.settings.ignore_bot_commands,
                            "Ignorar comandos (!...)",
                        )
                        .changed()
                    {
                        changed = true;
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("Tamaño de fuente:");
                        if ui
                            .add(egui::Slider::new(&mut self.settings.font_size, 11.0..=24.0))
                            .changed()
                        {
                            changed = true;
                        }
                    });

                    ui.add_space(6.0);
                    ui.label("Palabras destacadas (separadas por comas):");
                    if ui
                        .text_edit_singleline(&mut self.settings.highlight_words)
                        .changed()
                    {
                        changed = true;
                    }
                });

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
    fn render_stats_view(&self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Estadísticas de la sesión")
                .color(TEXT_PRIMARY)
                .size(20.0)
                .strong(),
        );
        ui.add_space(12.0);

        ui.horizontal(|ui| {
            let cards = [
                ("Total mensajes", format!("{}", self.messages.len()), ACCENT_VIOLET),
                (
                    "Twitch",
                    format!("{}", self.platform_msg_count(Platform::Twitch)),
                    platform_color(Platform::Twitch),
                ),
                (
                    "YouTube",
                    format!("{}", self.platform_msg_count(Platform::YouTube)),
                    platform_color(Platform::YouTube),
                ),
                (
                    "Kick",
                    format!("{}", self.platform_msg_count(Platform::Kick)),
                    platform_color(Platform::Kick),
                ),
            ];
            for (title, val, col) in cards {
                egui::Frame::none()
                    .fill(BG_CARD)
                    .rounding(Rounding::same(12.0))
                    .stroke(Stroke::new(1.0_f32, col))
                    .inner_margin(egui::Margin::same(16.0))
                    .show(ui, |ui| {
                        ui.set_min_width(140.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(title).color(TEXT_MUTED).size(12.5));
                            ui.label(RichText::new(val).color(TEXT_PRIMARY).size(26.0).strong());
                        });
                    });
            }
        });

        ui.add_space(20.0);
        ui.label(
            RichText::new(format!("Streams conectados ({})", self.streams.len()))
                .color(TEXT_PRIMARY)
                .size(16.0)
                .strong(),
        );
        ui.add_space(8.0);
        for s in &self.streams {
            egui::Frame::none()
                .fill(BG_CARD)
                .rounding(Rounding::same(10.0))
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let p_col = platform_color(s.platform);
                        ui.label(
                            RichText::new(s.platform.short_label())
                                .color(p_col)
                                .strong(),
                        );
                        ui.label(RichText::new(&s.channel_name).color(TEXT_PRIMARY));
                        ui.label(RichText::new(&s.url).color(TEXT_MUTED).size(11.5));
                    });
                });
        }
    }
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

fn load_state() -> PersistedState {
    if let Some(path) = config_path() {
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(state) = serde_json::from_str::<PersistedState>(&text) {
                return state;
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
            let _ = fs::write(path, json);
        }
    }
}
