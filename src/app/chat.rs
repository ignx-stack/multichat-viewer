use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};

use super::{EmoteCacheEntry, MultiChatApp, MAX_EMOTE_CACHE};
use crate::emotes::spawn_emote_download;
use crate::i18n::Strings;
use crate::theme::{
    draw_platform_badge, draw_role_pill, paint_glass_chrome, styled_primary_button, SurfaceStyle,
    ThemeSpec, GOLD_ACCENT,
};
use crate::types::MessageToken;
use crate::utils::readable_author_color_for_bg;

impl MultiChatApp {
    pub(super) fn render_chat_view(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        tr: &Strings,
        s: ThemeSpec,
    ) {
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
                            if styled_primary_button(ui, tr.empty_cta, Vec2::new(220.0, 38.0), s)
                                .clicked()
                            {
                                self.show_add_modal = true;
                            }
                        });
                    });
                if s.style != SurfaceStyle::FlatStudio {
                    paint_glass_chrome(ui.painter(), empty_card.response.rect, s.modal_rounding, s);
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
                                        RichText::new(msg.timestamp.strftime("%H:%M").to_string())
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

                                let author_col =
                                    readable_author_color_for_bg(&msg.author_color, s.is_light);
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
                                        action_filter_author = Some(msg.author_name.clone());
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
                                                    Some((EmoteCacheEntry::Loaded(anim), tick)) => {
                                                        self.emote_cache_tick =
                                                            self.emote_cache_tick.wrapping_add(1);
                                                        *tick = self.emote_cache_tick;
                                                        if anim.is_animated() {
                                                            has_visible_animated_emote = true;
                                                        }
                                                        let tex = anim.texture_at(
                                                            elapsed_ms,
                                                            self.settings.animate_emotes,
                                                        );
                                                        let resp = ui.add(
                                                            egui::Image::new(tex)
                                                                .fit_to_exact_size(Vec2::splat(
                                                                    emote_size,
                                                                )),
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
                                                        urls_to_fetch.push(emote.url.clone());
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
                        ui.painter()
                            .rect_filled(top_rim, Rounding::same(1.0), s.glass_inner_bevel);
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
                if self.emote_cache.len() >= MAX_EMOTE_CACHE && !self.evict_one_emote_cache_entry()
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
    }
}
