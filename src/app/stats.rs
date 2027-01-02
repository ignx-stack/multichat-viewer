use eframe::egui::{self, RichText, Rounding, Stroke, Vec2};
use std::collections::HashMap;

use super::widgets::{draw_status_dot, truncate_inline_error};
use super::MultiChatApp;
use crate::export::{export_messages, ExportFormat};
use crate::i18n::strings;
use crate::theme::{draw_error_banner, draw_platform_badge, paint_glass_chrome, spec_for};
use crate::types::{Platform, StreamStatus};
use crate::utils::platform_color;
impl MultiChatApp {
    pub(super) fn render_stats_view(&mut self, ui: &mut egui::Ui) {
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
                let tt_count = self.platform_msg_count(Platform::TikTok);
                let total_buffered = tw_count + yt_count + kick_count + tt_count;
                let buffered_total = total_buffered.max(1) as f32;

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

                        if total_buffered > 0 {
                            let mut cursor_x = rect.min.x;
                            for (platform, count) in [
                                (Platform::Twitch, tw_count),
                                (Platform::YouTube, yt_count),
                                (Platform::Kick, kick_count),
                                (Platform::TikTok, tt_count),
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
                                ("TikTok", Platform::TikTok, tt_count),
                            ] {
                                let pct = if total_buffered == 0 {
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
