use eframe::egui::{self, RichText, Rounding, Stroke, Vec2, ViewportCommand};

use super::widgets::{draw_modal_header, theme_display_name};
use super::{MultiChatApp, SettingsTab};
use crate::i18n::Strings;
use crate::sound_worker::SoundAlertKind;
use crate::theme::{
    apply_visuals, draw_error_banner, draw_theme_preview_card, paint_glass_chrome, spec_for,
    styled_primary_button, styled_secondary_button, ThemeSpec,
};
use crate::types::{Language, ObsOverlayTheme, Platform, UiTheme};
use crate::utils::extract_kick_chatroom_from_paste;

impl MultiChatApp {
    pub(super) fn render_modals(&mut self, ctx: &egui::Context, tr: &Strings, s: ThemeSpec) {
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

                                    ui.add_space(6.0);
                                    ui.separator();
                                    ui.add_space(4.0);

                                    ui.horizontal(|ui| {
                                        if ui
                                            .checkbox(
                                                &mut self.settings.sound_alerts_enabled,
                                                tr.setting_sound_enable,
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        if ui.small_button(tr.btn_sound_test).clicked() {
                                            self.sound.trigger(SoundAlertKind::Donation, true);
                                        }
                                    });
                                    ui.add_enabled_ui(self.settings.sound_alerts_enabled, |ui| {
                                        ui.horizontal(|ui| {
                                            if ui
                                                .checkbox(
                                                    &mut self.settings.sound_alert_donations,
                                                    tr.setting_sound_donations,
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            if ui
                                                .checkbox(
                                                    &mut self.settings.sound_alert_highlights,
                                                    tr.setting_sound_highlights,
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(tr.setting_sound_volume);
                                            if ui
                                                .add(
                                                    egui::Slider::new(
                                                        &mut self.settings.sound_alert_volume,
                                                        0.0..=1.0,
                                                    )
                                                    .step_by(0.05),
                                                )
                                                .changed()
                                            {
                                                self.sound
                                                    .set_volume(self.settings.sound_alert_volume);
                                                changed = true;
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(tr.setting_sound_cooldown);
                                            if ui
                                                .add(
                                                    egui::DragValue::new(
                                                        &mut self
                                                            .settings
                                                            .sound_alert_cooldown_secs,
                                                    )
                                                    .range(0..=60),
                                                )
                                                .changed()
                                            {
                                                self.sound.set_cooldown_secs(
                                                    self.settings.sound_alert_cooldown_secs,
                                                );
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
                                                (ObsOverlayTheme::AquaNight, "Aqua Night"),
                                                (ObsOverlayTheme::FrostedAurora, "Frosted Aurora"),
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
                                        ui.horizontal(|ui| {
                                            if ui
                                                .checkbox(
                                                    &mut self.settings.obs_overlay_align_top,
                                                    tr.setting_obs_align_top,
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            if ui
                                                .checkbox(
                                                    &mut self.settings.obs_overlay_donations_only,
                                                    tr.setting_obs_donations_only,
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        });
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(tr.setting_obs_platform);
                                            for (pf, label) in [
                                                (None, tr.filter_all),
                                                (Some(Platform::Twitch), "Twitch"),
                                                (Some(Platform::YouTube), "YouTube"),
                                                (Some(Platform::Kick), "Kick"),
                                                (Some(Platform::TikTok), "TikTok"),
                                            ] {
                                                if styled_secondary_button(
                                                    ui,
                                                    label,
                                                    self.settings.obs_overlay_platform == pf,
                                                    None,
                                                    Vec2::new(56.0, 24.0),
                                                    s,
                                                )
                                                .clicked()
                                                {
                                                    self.settings.obs_overlay_platform = pf;
                                                    changed = true;
                                                }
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
