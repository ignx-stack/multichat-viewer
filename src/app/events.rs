use eframe::egui::{self, RichText, Rounding, Stroke, Vec2};

use super::MultiChatApp;
use crate::i18n::Strings;
use crate::theme::{
    draw_platform_badge, draw_role_pill, paint_glass_chrome, styled_secondary_button, ThemeSpec,
    GOLD_ACCENT,
};
use crate::types::ChatMessage;
use crate::utils::readable_author_color_for_bg;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum EventsFilter {
    #[default]
    All,
    Donations,
    Highlights,
}

pub(super) fn matches_events_filter(
    msg: &ChatMessage,
    highlighted: bool,
    filter: EventsFilter,
) -> bool {
    match filter {
        EventsFilter::All => msg.is_donation || highlighted,
        EventsFilter::Donations => msg.is_donation,
        EventsFilter::Highlights => highlighted,
    }
}

impl MultiChatApp {
    pub(super) fn event_count(&self) -> usize {
        self.messages
            .iter()
            .filter(|m| {
                !self.is_user_muted(&m.author_name)
                    && matches_events_filter(m, self.is_highlighted(m), EventsFilter::All)
            })
            .count()
    }

    pub(super) fn render_events_view(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        tr: &Strings,
        s: ThemeSpec,
    ) {
        let mut action_filter_author: Option<String> = None;
        let mut action_mute_author: Option<String> = None;
        let font_size = self.settings.font_size;

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr.events_title)
                    .color(s.text_primary)
                    .size(20.0)
                    .strong(),
            );
            ui.add_space(10.0);
            for (kind, label) in [
                (EventsFilter::All, tr.events_filter_all),
                (EventsFilter::Donations, tr.events_filter_donations),
                (EventsFilter::Highlights, tr.events_filter_highlights),
            ] {
                let active = self.events_filter == kind;
                if styled_secondary_button(
                    ui,
                    label,
                    active,
                    if active { Some(s.accent) } else { None },
                    Vec2::new(0.0, 26.0),
                    s,
                )
                .clicked()
                {
                    self.events_filter = kind;
                }
            }
        });
        ui.add_space(12.0);

        let matching: Vec<(usize, bool)> = self
            .messages
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(idx, m)| {
                if self.is_user_muted(&m.author_name) {
                    return None;
                }
                if let Some(pf) = self.platform_filter {
                    if m.platform != pf {
                        return None;
                    }
                }
                let highlighted = self.is_highlighted(m);
                if matches_events_filter(m, highlighted, self.events_filter) {
                    Some((idx, highlighted))
                } else {
                    None
                }
            })
            .collect();

        if matching.is_empty() {
            let empty_card = egui::Frame::none()
                .fill(s.bg_card)
                .rounding(Rounding::same(s.card_rounding))
                .stroke(Stroke::new(1.0_f32, s.border_hairline))
                .inner_margin(egui::Margin::symmetric(24.0, 28.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(tr.events_empty)
                                .color(s.text_muted)
                                .size(13.5),
                        );
                    });
                });
            paint_glass_chrome(ui.painter(), empty_card.response.rect, s.card_rounding, s);
            return;
        }

        egui::ScrollArea::vertical()
            .id_salt("events_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for (idx, highlighted) in matching {
                    let msg = &self.messages[idx];
                    let accent_bar = if msg.is_donation {
                        s.donation_bar
                    } else {
                        s.accent
                    };

                    let card = egui::Frame::none()
                        .fill(if msg.is_donation {
                            s.donation_row_bg
                        } else {
                            s.accent_soft
                        })
                        .rounding(Rounding::same(s.card_rounding))
                        .stroke(Stroke::new(
                            1.0_f32,
                            if msg.is_donation {
                                s.donation_row_border
                            } else {
                                s.accent
                            },
                        ))
                        .inner_margin(egui::Margin {
                            left: 14.0,
                            right: 12.0,
                            top: 9.0,
                            bottom: 9.0,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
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
                                            .size((font_size - 2.5).max(11.0))
                                            .monospace(),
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
                                                .size(font_size)
                                                .strong(),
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

                                if let Some(ref badge) = msg.donation_text {
                                    egui::Frame::none()
                                        .fill(s.donation_pill_bg)
                                        .rounding(Rounding::same(5.0))
                                        .inner_margin(egui::Margin::symmetric(7.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(badge)
                                                    .color(s.donation_pill_fg)
                                                    .size(11.0)
                                                    .strong(),
                                            );
                                        });
                                }
                                if highlighted {
                                    egui::Frame::none()
                                        .fill(s.accent_soft)
                                        .rounding(Rounding::same(5.0))
                                        .inner_margin(egui::Margin::symmetric(7.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(tr.events_highlight_tag)
                                                    .color(s.accent_text)
                                                    .size(10.5)
                                                    .strong(),
                                            );
                                        });
                                }
                            });

                            if !msg.raw_text.trim().is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(&msg.raw_text)
                                        .color(s.text_primary)
                                        .size(font_size),
                                );
                            }
                        });

                    let r = card.response.rect;
                    let bar = egui::Rect::from_min_max(
                        egui::pos2(r.min.x + 1.0, r.min.y + 4.0),
                        egui::pos2(r.min.x + 4.0, r.max.y - 4.0),
                    );
                    ui.painter()
                        .rect_filled(bar, Rounding::same(2.0), accent_bar);
                    paint_glass_chrome(ui.painter(), r, s.card_rounding, s);
                    ui.add_space(6.0);
                }
            });

        if let Some(author) = action_filter_author {
            self.quick_input = author.clone();
            self.search_filter = author.to_lowercase();
            self.active_tab = super::ActiveTab::Chat;
        }
        if let Some(author) = action_mute_author {
            self.mute_user(&author);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Platform;
    use jiff::ZonedDateTime;

    fn sample_msg(donation: Option<&str>) -> ChatMessage {
        ChatMessage {
            platform: Platform::Twitch,
            author_name: "viewer".into(),
            author_color: "#7C3AED".into(),
            is_owner: false,
            is_moderator: false,
            tokens: Vec::new(),
            raw_text: "hello".into(),
            timestamp: ZonedDateTime::now(),
            is_donation: donation.is_some(),
            donation_text: donation.map(str::to_string),
            reply_to: None,
        }
    }

    #[test]
    fn filters_events_by_donation_and_highlight_category() {
        let regular = sample_msg(None);
        let donation = sample_msg(Some("500 Bits"));

        assert!(!matches_events_filter(&regular, false, EventsFilter::All));
        assert!(matches_events_filter(&regular, true, EventsFilter::All));
        assert!(!matches_events_filter(
            &regular,
            true,
            EventsFilter::Donations
        ));
        assert!(matches_events_filter(
            &regular,
            true,
            EventsFilter::Highlights
        ));

        assert!(matches_events_filter(&donation, false, EventsFilter::All));
        assert!(matches_events_filter(
            &donation,
            false,
            EventsFilter::Donations
        ));
        assert!(!matches_events_filter(
            &donation,
            false,
            EventsFilter::Highlights
        ));
    }
}
