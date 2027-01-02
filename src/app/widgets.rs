use eframe::egui::{
    self, Color32, RichText, Rounding, Stroke, TextureHandle, TextureOptions, Vec2,
};

use crate::theme::{paint_focus_ring, paint_vector_icon, NavIcon, SurfaceStyle, ThemeSpec};
use crate::types::UiTheme;
pub(super) fn theme_display_name(theme: UiTheme) -> &'static str {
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

pub(super) fn draw_icon_button(
    ui: &mut egui::Ui,
    icon: NavIcon,
    tooltip: &str,
    s: ThemeSpec,
) -> bool {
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

pub(super) fn draw_modal_header(ui: &mut egui::Ui, title: &str, s: ThemeSpec) -> bool {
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

pub(super) fn draw_sidebar_nav_item(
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

pub(super) fn looks_like_stream_url(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    lower.contains("://")
        || lower.contains("twitch.tv/")
        || lower.contains("youtube.com/")
        || lower.contains("youtu.be/")
        || lower.contains("kick.com/")
        || lower.contains("tiktok.com/")
}

pub(super) fn truncate_inline_error(msg: &str, max_chars: usize) -> String {
    let mut chars = msg.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

pub(super) fn draw_status_dot(ui: &mut egui::Ui, color: Color32, diameter: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), diameter * 0.5, color);
    response
}

pub(super) fn load_app_icon_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let bytes = include_bytes!("../../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("app_icon", color_img, TextureOptions::LINEAR))
}
