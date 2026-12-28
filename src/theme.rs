use std::collections::HashMap;

use eframe::egui::{
    self, pos2, Color32, ColorImage, Mesh, Rect, RichText, Rounding, Shape, Stroke, TextureHandle,
    TextureOptions, Vec2,
};

use crate::types::{Platform, UiTheme};
use crate::utils::platform_color;

pub const LIVE_GREEN: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
pub const LIVE_GREEN_DARK: Color32 = Color32::from_rgb(0x15, 0x80, 0x3D);
pub const LIVE_RED: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
pub const GOLD_ACCENT: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SurfaceStyle {
    /// Original flat dark studio surfaces (Neon, Slate, Emerald, HighContrast).
    FlatStudio,
    /// Glossy Windows Vista/7 / Web 2.0 Aqua glass with specular sheen and sky/water backdrop.
    FrutigerAero,
    /// Contemporary dark glassmorphism / Mica with ambient aurora backdrop.
    FrostedGlass,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackdropKind {
    None,
    FrutigerDay,
    FrutigerNight,
    FrostedAurora,
}

#[derive(Clone, Copy)]
pub struct ThemeSpec {
    pub style: SurfaceStyle,
    pub backdrop: BackdropKind,
    pub is_light: bool,
    pub bg_dark: Color32,
    pub bg_sidebar: Color32,
    pub bg_header: Color32,
    pub bg_bottom: Color32,
    pub bg_modal: Color32,
    pub bg_card: Color32,
    pub bg_row_even: Color32,
    pub bg_row_alt: Color32,
    pub bg_input: Color32,
    pub bg_hover: Color32,
    pub border_subtle: Color32,
    pub border_hairline: Color32,
    pub glass_inner_bevel: Color32,
    pub accent: Color32,
    pub accent_top: Color32,
    pub accent_bottom: Color32,
    pub accent_soft: Color32,
    pub accent_text: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub donation_row_bg: Color32,
    pub donation_row_border: Color32,
    pub donation_bar: Color32,
    pub donation_pill_bg: Color32,
    pub donation_pill_fg: Color32,
    pub live_green: Color32,
    pub scrim_color: Color32,
    pub card_rounding: f32,
    pub button_rounding: f32,
    pub modal_rounding: f32,
    pub preview_swatches: [Color32; 3],
}

pub fn spec_for(theme: UiTheme) -> ThemeSpec {
    match theme {
        UiTheme::NeonViolet => ThemeSpec {
            style: SurfaceStyle::FlatStudio,
            backdrop: BackdropKind::None,
            is_light: false,
            bg_dark: Color32::from_rgb(0x0B, 0x0C, 0x10),
            bg_sidebar: Color32::from_rgb(0x10, 0x12, 0x18),
            bg_header: Color32::from_rgb(0x0B, 0x0C, 0x10),
            bg_bottom: Color32::from_rgb(0x10, 0x12, 0x18),
            bg_modal: Color32::from_rgb(0x10, 0x12, 0x18),
            bg_card: Color32::from_rgb(0x16, 0x19, 0x22),
            bg_row_even: Color32::TRANSPARENT,
            bg_row_alt: Color32::from_rgb(0x11, 0x13, 0x1A),
            bg_input: Color32::from_rgb(0x13, 0x16, 0x1F),
            bg_hover: Color32::from_rgb(0x1E, 0x22, 0x30),
            border_subtle: Color32::from_rgb(0x26, 0x2B, 0x3A),
            border_hairline: Color32::from_rgb(0x1C, 0x20, 0x2C),
            glass_inner_bevel: Color32::TRANSPARENT,
            accent: Color32::from_rgb(0x8B, 0x5C, 0xF6),
            accent_top: Color32::from_rgb(0x9D, 0x74, 0xFA),
            accent_bottom: Color32::from_rgb(0x7C, 0x3A, 0xED),
            accent_soft: Color32::from_rgba_unmultiplied(0x8B, 0x5C, 0xF6, 36),
            accent_text: Color32::WHITE,
            text_primary: Color32::from_rgb(0xF3, 0xF4, 0xF6),
            text_secondary: Color32::from_rgb(0xC5, 0xCB, 0xD8),
            text_muted: Color32::from_rgb(0x7E, 0x87, 0x9B),
            donation_row_bg: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 26),
            donation_row_border: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 68),
            donation_bar: GOLD_ACCENT,
            donation_pill_bg: Color32::from_rgb(0xD9, 0x77, 0x06),
            donation_pill_fg: Color32::from_rgb(0xFF, 0xFB, 0xEB),
            live_green: LIVE_GREEN,
            scrim_color: Color32::from_rgba_unmultiplied(0, 0, 0, 155),
            card_rounding: 10.0,
            button_rounding: 7.0,
            modal_rounding: 12.0,
            preview_swatches: [
                Color32::from_rgb(0x0B, 0x0C, 0x10),
                Color32::from_rgb(0x16, 0x19, 0x22),
                Color32::from_rgb(0x8B, 0x5C, 0xF6),
            ],
        },
        UiTheme::MidnightSlate => ThemeSpec {
            style: SurfaceStyle::FlatStudio,
            backdrop: BackdropKind::None,
            is_light: false,
            bg_dark: Color32::from_rgb(0x09, 0x0D, 0x14),
            bg_sidebar: Color32::from_rgb(0x0E, 0x14, 0x1F),
            bg_header: Color32::from_rgb(0x09, 0x0D, 0x14),
            bg_bottom: Color32::from_rgb(0x0E, 0x14, 0x1F),
            bg_modal: Color32::from_rgb(0x0E, 0x14, 0x1F),
            bg_card: Color32::from_rgb(0x14, 0x1C, 0x2B),
            bg_row_even: Color32::TRANSPARENT,
            bg_row_alt: Color32::from_rgb(0x0E, 0x14, 0x20),
            bg_input: Color32::from_rgb(0x11, 0x18, 0x26),
            bg_hover: Color32::from_rgb(0x1C, 0x27, 0x3B),
            border_subtle: Color32::from_rgb(0x23, 0x30, 0x47),
            border_hairline: Color32::from_rgb(0x18, 0x22, 0x34),
            glass_inner_bevel: Color32::TRANSPARENT,
            accent: Color32::from_rgb(0x3B, 0x82, 0xF6),
            accent_top: Color32::from_rgb(0x60, 0xA5, 0xFA),
            accent_bottom: Color32::from_rgb(0x25, 0x63, 0xEB),
            accent_soft: Color32::from_rgba_unmultiplied(0x3B, 0x82, 0xF6, 36),
            accent_text: Color32::WHITE,
            text_primary: Color32::from_rgb(0xF1, 0xF5, 0xF9),
            text_secondary: Color32::from_rgb(0xBF, 0xCB, 0xDC),
            text_muted: Color32::from_rgb(0x7D, 0x90, 0xAA),
            donation_row_bg: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 26),
            donation_row_border: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 68),
            donation_bar: GOLD_ACCENT,
            donation_pill_bg: Color32::from_rgb(0xD9, 0x77, 0x06),
            donation_pill_fg: Color32::from_rgb(0xFF, 0xFB, 0xEB),
            live_green: LIVE_GREEN,
            scrim_color: Color32::from_rgba_unmultiplied(0, 0, 0, 155),
            card_rounding: 10.0,
            button_rounding: 7.0,
            modal_rounding: 12.0,
            preview_swatches: [
                Color32::from_rgb(0x09, 0x0D, 0x14),
                Color32::from_rgb(0x14, 0x1C, 0x2B),
                Color32::from_rgb(0x3B, 0x82, 0xF6),
            ],
        },
        UiTheme::CyberEmerald => ThemeSpec {
            style: SurfaceStyle::FlatStudio,
            backdrop: BackdropKind::None,
            is_light: false,
            bg_dark: Color32::from_rgb(0x08, 0x10, 0x0E),
            bg_sidebar: Color32::from_rgb(0x0D, 0x17, 0x14),
            bg_header: Color32::from_rgb(0x08, 0x10, 0x0E),
            bg_bottom: Color32::from_rgb(0x0D, 0x17, 0x14),
            bg_modal: Color32::from_rgb(0x0D, 0x17, 0x14),
            bg_card: Color32::from_rgb(0x12, 0x20, 0x1C),
            bg_row_even: Color32::TRANSPARENT,
            bg_row_alt: Color32::from_rgb(0x0D, 0x18, 0x15),
            bg_input: Color32::from_rgb(0x0F, 0x1C, 0x18),
            bg_hover: Color32::from_rgb(0x19, 0x2D, 0x27),
            border_subtle: Color32::from_rgb(0x20, 0x38, 0x31),
            border_hairline: Color32::from_rgb(0x16, 0x28, 0x23),
            glass_inner_bevel: Color32::TRANSPARENT,
            accent: Color32::from_rgb(0x10, 0xB9, 0x81),
            accent_top: Color32::from_rgb(0x34, 0xD3, 0x99),
            accent_bottom: Color32::from_rgb(0x05, 0x96, 0x69),
            accent_soft: Color32::from_rgba_unmultiplied(0x10, 0xB9, 0x81, 36),
            accent_text: Color32::WHITE,
            text_primary: Color32::from_rgb(0xEC, 0xFD, 0xF5),
            text_secondary: Color32::from_rgb(0xB4, 0xD2, 0xC8),
            text_muted: Color32::from_rgb(0x76, 0x9D, 0x90),
            donation_row_bg: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 26),
            donation_row_border: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 68),
            donation_bar: GOLD_ACCENT,
            donation_pill_bg: Color32::from_rgb(0xD9, 0x77, 0x06),
            donation_pill_fg: Color32::from_rgb(0xFF, 0xFB, 0xEB),
            live_green: LIVE_GREEN,
            scrim_color: Color32::from_rgba_unmultiplied(0, 0, 0, 155),
            card_rounding: 10.0,
            button_rounding: 7.0,
            modal_rounding: 12.0,
            preview_swatches: [
                Color32::from_rgb(0x08, 0x10, 0x0E),
                Color32::from_rgb(0x12, 0x20, 0x1C),
                Color32::from_rgb(0x10, 0xB9, 0x81),
            ],
        },
        UiTheme::HighContrast => ThemeSpec {
            style: SurfaceStyle::FlatStudio,
            backdrop: BackdropKind::None,
            is_light: false,
            bg_dark: Color32::from_rgb(0x00, 0x00, 0x00),
            bg_sidebar: Color32::from_rgb(0x09, 0x09, 0x0B),
            bg_header: Color32::from_rgb(0x00, 0x00, 0x00),
            bg_bottom: Color32::from_rgb(0x09, 0x09, 0x0B),
            bg_modal: Color32::from_rgb(0x09, 0x09, 0x0B),
            bg_card: Color32::from_rgb(0x12, 0x12, 0x15),
            bg_row_even: Color32::TRANSPARENT,
            bg_row_alt: Color32::from_rgb(0x0B, 0x0B, 0x0E),
            bg_input: Color32::from_rgb(0x0F, 0x0F, 0x12),
            bg_hover: Color32::from_rgb(0x1F, 0x1F, 0x24),
            border_subtle: Color32::from_rgb(0x45, 0x45, 0x4E),
            border_hairline: Color32::from_rgb(0x2A, 0x2A, 0x30),
            glass_inner_bevel: Color32::TRANSPARENT,
            accent: Color32::from_rgb(0xF5, 0x9E, 0x0B),
            accent_top: Color32::from_rgb(0xFB, 0xBF, 0x24),
            accent_bottom: Color32::from_rgb(0xD9, 0x77, 0x06),
            accent_soft: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 46),
            accent_text: Color32::from_rgb(0x09, 0x09, 0x0B),
            text_primary: Color32::WHITE,
            text_secondary: Color32::from_rgb(0xE4, 0xE4, 0xE7),
            text_muted: Color32::from_rgb(0xA1, 0xA1, 0xAA),
            donation_row_bg: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 34),
            donation_row_border: Color32::from_rgb(0xF5, 0x9E, 0x0B),
            donation_bar: GOLD_ACCENT,
            donation_pill_bg: GOLD_ACCENT,
            donation_pill_fg: Color32::from_rgb(0x09, 0x09, 0x0B),
            live_green: LIVE_GREEN,
            scrim_color: Color32::from_rgba_unmultiplied(0, 0, 0, 175),
            card_rounding: 9.0,
            button_rounding: 7.0,
            modal_rounding: 11.0,
            preview_swatches: [
                Color32::BLACK,
                Color32::from_rgb(0x18, 0x18, 0x1B),
                Color32::from_rgb(0xF5, 0x9E, 0x0B),
            ],
        },
        UiTheme::FrutigerAero => ThemeSpec {
            style: SurfaceStyle::FrutigerAero,
            backdrop: BackdropKind::FrutigerDay,
            is_light: true,
            bg_dark: Color32::from_rgba_unmultiplied(0xE8, 0xF7, 0xFF, 28),
            bg_sidebar: Color32::from_rgba_unmultiplied(0xF2, 0xFB, 0xFF, 208),
            bg_header: Color32::from_rgba_unmultiplied(0xEB, 0xF8, 0xFF, 212),
            bg_bottom: Color32::from_rgba_unmultiplied(0xEE, 0xFA, 0xFF, 218),
            bg_modal: Color32::from_rgba_unmultiplied(0xF4, 0xFB, 0xFF, 246),
            bg_card: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 224),
            bg_row_even: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 226),
            bg_row_alt: Color32::from_rgba_unmultiplied(0xE4, 0xF6, 0xFF, 218),
            bg_input: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 242),
            bg_hover: Color32::from_rgba_unmultiplied(0xD4, 0xF0, 0xFF, 236),
            border_subtle: Color32::from_rgba_unmultiplied(0x3B, 0x9C, 0xD4, 195),
            border_hairline: Color32::from_rgba_unmultiplied(0x5E, 0xB8, 0xE6, 165),
            glass_inner_bevel: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 220),
            accent: Color32::from_rgb(0x02, 0x7A, 0xC2),
            accent_top: Color32::from_rgb(0x38, 0xBD, 0xF8),
            accent_bottom: Color32::from_rgb(0x03, 0x5A, 0x8E),
            accent_soft: Color32::from_rgba_unmultiplied(0x0E, 0xA5, 0xE9, 54),
            accent_text: Color32::WHITE,
            text_primary: Color32::from_rgb(0x0A, 0x25, 0x40),
            text_secondary: Color32::from_rgb(0x21, 0x4C, 0x73),
            text_muted: Color32::from_rgb(0x47, 0x73, 0x99),
            donation_row_bg: Color32::from_rgba_unmultiplied(0xFF, 0xF3, 0xC4, 236),
            donation_row_border: Color32::from_rgb(0xD9, 0x77, 0x06),
            donation_bar: Color32::from_rgb(0xD9, 0x77, 0x06),
            donation_pill_bg: Color32::from_rgb(0xB4, 0x53, 0x09),
            donation_pill_fg: Color32::WHITE,
            live_green: LIVE_GREEN_DARK,
            scrim_color: Color32::from_rgba_unmultiplied(0x0C, 0x35, 0x59, 108),
            card_rounding: 13.0,
            button_rounding: 11.0,
            modal_rounding: 16.0,
            preview_swatches: [
                Color32::from_rgb(0x38, 0xBD, 0xF8),
                Color32::from_rgb(0xEC, 0xFA, 0xFF),
                Color32::from_rgb(0x22, 0xC5, 0x5E),
            ],
        },
        UiTheme::FrutigerAquaNight => ThemeSpec {
            style: SurfaceStyle::FrutigerAero,
            backdrop: BackdropKind::FrutigerNight,
            is_light: false,
            bg_dark: Color32::from_rgba_unmultiplied(0x04, 0x16, 0x2C, 36),
            bg_sidebar: Color32::from_rgba_unmultiplied(0x08, 0x21, 0x3F, 204),
            bg_header: Color32::from_rgba_unmultiplied(0x07, 0x20, 0x3D, 208),
            bg_bottom: Color32::from_rgba_unmultiplied(0x08, 0x21, 0x3F, 214),
            bg_modal: Color32::from_rgba_unmultiplied(0x0A, 0x26, 0x47, 244),
            bg_card: Color32::from_rgba_unmultiplied(0x0E, 0x31, 0x58, 204),
            bg_row_even: Color32::from_rgba_unmultiplied(0x0B, 0x29, 0x4C, 184),
            bg_row_alt: Color32::from_rgba_unmultiplied(0x10, 0x36, 0x61, 198),
            bg_input: Color32::from_rgba_unmultiplied(0x07, 0x1D, 0x37, 232),
            bg_hover: Color32::from_rgba_unmultiplied(0x16, 0x46, 0x78, 224),
            border_subtle: Color32::from_rgba_unmultiplied(0x56, 0xCC, 0xF2, 132),
            border_hairline: Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 86),
            glass_inner_bevel: Color32::from_rgba_unmultiplied(0xBA, 0xE6, 0xFD, 96),
            accent: Color32::from_rgb(0x02, 0x84, 0xC7),
            accent_top: Color32::from_rgb(0x22, 0xD3, 0xEE),
            accent_bottom: Color32::from_rgb(0x0C, 0x59, 0x84),
            accent_soft: Color32::from_rgba_unmultiplied(0x22, 0xD3, 0xEE, 58),
            accent_text: Color32::WHITE,
            text_primary: Color32::from_rgb(0xEC, 0xFE, 0xFF),
            text_secondary: Color32::from_rgb(0xBA, 0xE6, 0xFD),
            text_muted: Color32::from_rgb(0x7D, 0xB8, 0xDA),
            donation_row_bg: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 34),
            donation_row_border: Color32::from_rgba_unmultiplied(0xFB, 0xBF, 0x24, 150),
            donation_bar: Color32::from_rgb(0xFB, 0xBF, 0x24),
            donation_pill_bg: Color32::from_rgb(0xD9, 0x77, 0x06),
            donation_pill_fg: Color32::from_rgb(0xFF, 0xFB, 0xEB),
            live_green: Color32::from_rgb(0x4A, 0xDE, 0x80),
            scrim_color: Color32::from_rgba_unmultiplied(0x02, 0x0B, 0x18, 165),
            card_rounding: 13.0,
            button_rounding: 11.0,
            modal_rounding: 16.0,
            preview_swatches: [
                Color32::from_rgb(0x06, 0x24, 0x45),
                Color32::from_rgb(0x0E, 0x4D, 0x7A),
                Color32::from_rgb(0x22, 0xD3, 0xEE),
            ],
        },
        UiTheme::FrostedAurora => ThemeSpec {
            style: SurfaceStyle::FrostedGlass,
            backdrop: BackdropKind::FrostedAurora,
            is_light: false,
            bg_dark: Color32::from_rgba_unmultiplied(0x0B, 0x0E, 0x1B, 96),
            bg_sidebar: Color32::from_rgba_unmultiplied(0x13, 0x17, 0x28, 210),
            bg_header: Color32::from_rgba_unmultiplied(0x12, 0x16, 0x26, 206),
            bg_bottom: Color32::from_rgba_unmultiplied(0x13, 0x17, 0x28, 216),
            bg_modal: Color32::from_rgba_unmultiplied(0x16, 0x1B, 0x2E, 242),
            bg_card: Color32::from_rgba_unmultiplied(0x1E, 0x24, 0x3B, 198),
            bg_row_even: Color32::from_rgba_unmultiplied(0x18, 0x1D, 0x31, 148),
            bg_row_alt: Color32::from_rgba_unmultiplied(0x20, 0x27, 0x42, 168),
            bg_input: Color32::from_rgba_unmultiplied(0x11, 0x15, 0x26, 228),
            bg_hover: Color32::from_rgba_unmultiplied(0x2A, 0x33, 0x54, 215),
            border_subtle: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 44),
            border_hairline: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 24),
            glass_inner_bevel: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 32),
            accent: Color32::from_rgb(0xA8, 0x55, 0xF7),
            accent_top: Color32::from_rgb(0xC0, 0x84, 0xFC),
            accent_bottom: Color32::from_rgb(0x7E, 0x22, 0xCE),
            accent_soft: Color32::from_rgba_unmultiplied(0xA8, 0x55, 0xF7, 56),
            accent_text: Color32::WHITE,
            text_primary: Color32::from_rgb(0xF8, 0xFA, 0xFC),
            text_secondary: Color32::from_rgb(0xCB, 0xD5, 0xE1),
            text_muted: Color32::from_rgb(0x8B, 0x99, 0xB5),
            donation_row_bg: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 30),
            donation_row_border: Color32::from_rgba_unmultiplied(0xFB, 0xBF, 0x24, 128),
            donation_bar: GOLD_ACCENT,
            donation_pill_bg: Color32::from_rgb(0xD9, 0x77, 0x06),
            donation_pill_fg: Color32::from_rgb(0xFF, 0xFB, 0xEB),
            live_green: LIVE_GREEN,
            scrim_color: Color32::from_rgba_unmultiplied(0x04, 0x06, 0x10, 165),
            card_rounding: 12.0,
            button_rounding: 9.0,
            modal_rounding: 14.0,
            preview_swatches: [
                Color32::from_rgb(0x11, 0x14, 0x26),
                Color32::from_rgb(0x38, 0xBD, 0xF8),
                Color32::from_rgb(0xC0, 0x84, 0xFC),
            ],
        },
    }
}

pub fn apply_visuals(ctx: &egui::Context, s: ThemeSpec) {
    let mut visuals = if s.is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.override_text_color = Some(s.text_primary);
    visuals.window_fill = s.bg_modal;
    visuals.window_stroke = Stroke::new(1.0_f32, s.border_subtle);
    visuals.window_rounding = Rounding::same(s.modal_rounding);
    visuals.panel_fill = s.bg_dark;
    visuals.extreme_bg_color = s.bg_input;
    visuals.faint_bg_color = s.bg_row_alt;
    visuals.widgets.noninteractive.bg_fill = s.bg_card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, s.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, s.text_secondary);
    visuals.widgets.inactive.bg_fill = s.bg_card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, s.border_subtle);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.2_f32, s.text_primary);
    visuals.widgets.inactive.rounding = Rounding::same(s.button_rounding);
    visuals.widgets.hovered.bg_fill = s.bg_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, s.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.4_f32, s.text_primary);
    visuals.widgets.hovered.rounding = Rounding::same(s.button_rounding);
    visuals.widgets.active.bg_fill = s.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, s.accent_top);
    visuals.widgets.active.fg_stroke = Stroke::new(1.4_f32, s.accent_text);
    visuals.widgets.active.rounding = Rounding::same(s.button_rounding);
    visuals.selection.bg_fill = s.accent;
    visuals.selection.stroke = Stroke::new(1.0_f32, s.accent_text);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 10.0),
        blur: 28.0,
        spread: 0.0,
        color: if s.is_light {
            Color32::from_rgba_unmultiplied(0x0B, 0x41, 0x6E, 52)
        } else {
            Color32::from_rgba_unmultiplied(0, 0, 0, 115)
        },
    };
    ctx.set_visuals(visuals);
}

#[derive(Default)]
pub struct BackdropCache {
    textures: HashMap<BackdropKind, TextureHandle>,
}

impl BackdropCache {
    pub fn paint(&mut self, ctx: &egui::Context, kind: BackdropKind) {
        if kind == BackdropKind::None {
            return;
        }
        let tex = self
            .textures
            .entry(kind)
            .or_insert_with(|| generate_backdrop_texture(ctx, kind));
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::background()).image(
            tex.id(),
            screen,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}

fn blend_rgb(dst: [f32; 3], src: [f32; 3], alpha: f32) -> [f32; 3] {
    let a = alpha.clamp(0.0, 1.0);
    [
        dst[0] * (1.0 - a) + src[0] * a,
        dst[1] * (1.0 - a) + src[1] * a,
        dst[2] * (1.0 - a) + src[2] * a,
    ]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn generate_backdrop_texture(ctx: &egui::Context, kind: BackdropKind) -> TextureHandle {
    const W: usize = 480;
    const H: usize = 320;
    let mut rgba = vec![255u8; W * H * 4];

    for y in 0..H {
        let v = y as f32 / (H - 1) as f32;
        for x in 0..W {
            let u = x as f32 / (W - 1) as f32;
            let rgb = match kind {
                BackdropKind::FrutigerDay => sample_frutiger_day(u, v),
                BackdropKind::FrutigerNight => sample_frutiger_night(u, v),
                BackdropKind::FrostedAurora => sample_frosted_aurora(u, v),
                BackdropKind::None => [0.0, 0.0, 0.0],
            };
            let idx = (y * W + x) * 4;
            rgba[idx] = rgb[0].clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = rgb[1].clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = rgb[2].clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }

    let img = ColorImage::from_rgba_unmultiplied([W, H], &rgba);
    let name = match kind {
        BackdropKind::FrutigerDay => "backdrop_frutiger_day",
        BackdropKind::FrutigerNight => "backdrop_frutiger_night",
        BackdropKind::FrostedAurora => "backdrop_frosted_aurora",
        BackdropKind::None => "backdrop_none",
    };
    ctx.load_texture(name, img, TextureOptions::LINEAR)
}

fn sample_frutiger_day(u: f32, v: f32) -> [f32; 3] {
    // Classic sky cerulean -> luminous ice horizon -> fresh aqua-mint meadow bottom
    let top = [28.0, 152.0, 232.0];
    let upper_mid = [98.0, 204.0, 250.0];
    let lower_mid = [196.0, 241.0, 255.0];
    let bottom = [132.0, 234.0, 198.0];

    let mut col = if v < 0.38 {
        lerp_rgb(top, upper_mid, v / 0.38)
    } else if v < 0.74 {
        lerp_rgb(upper_mid, lower_mid, (v - 0.38) / 0.36)
    } else {
        lerp_rgb(lower_mid, bottom, (v - 0.74) / 0.26)
    };

    // Radiant sun-bloom in upper right
    let d_sun = ((u - 0.84).powi(2) * 1.4 + (v - 0.14).powi(2)).sqrt();
    let sun_glow = (1.0 - smoothstep(0.0, 0.58, d_sun)).powf(1.8) * 0.58;
    col = blend_rgb(col, [255.0, 255.0, 255.0], sun_glow);

    // Sweeping Frutiger Aero luminous wave curves across mid-lower canvas
    let wave1 = 0.64 + 0.09 * (u * 4.2 + 0.5).sin() - 0.10 * u;
    let dist_w1 = (v - wave1).abs();
    let ribbon1 = (1.0 - smoothstep(0.0, 0.11, dist_w1)) * 0.38;
    col = blend_rgb(col, [255.0, 255.0, 255.0], ribbon1);

    let wave2 = 0.78 + 0.07 * (u * 3.5 + 1.8).cos() + 0.06 * (1.0 - u);
    let below_w2 = smoothstep(wave2 - 0.03, wave2 + 0.08, v);
    col = blend_rgb(col, [72.0, 214.0, 156.0], below_w2 * 0.36);

    // Soft glass bubbles & bokeh orbs (with glossy rim + specular highlight)
    let bubbles: &[(f32, f32, f32, f32)] = &[
        (0.14, 0.22, 0.11, 0.28),
        (0.28, 0.82, 0.13, 0.25),
        (0.76, 0.28, 0.09, 0.30),
        (0.88, 0.72, 0.15, 0.28),
        (0.55, 0.18, 0.07, 0.22),
        (0.66, 0.85, 0.08, 0.26),
        (0.92, 0.42, 0.06, 0.28),
    ];
    for &(bx, by, rad, strength) in bubbles {
        let dx = (u - bx) * 1.5;
        let dy = v - by;
        let d = (dx * dx + dy * dy).sqrt();
        if d < rad * 1.3 {
            let body = (1.0 - smoothstep(rad * 0.65, rad, d)) * strength * 0.45;
            let rim = (1.0 - smoothstep(0.0, rad * 0.16, (d - rad * 0.90).abs())) * strength * 1.1;
            let spec_d = ((dx + rad * 0.32).powi(2) + (dy + rad * 0.32).powi(2)).sqrt();
            let spec = (1.0 - smoothstep(0.0, rad * 0.28, spec_d)) * strength * 1.3;
            col = blend_rgb(col, [255.0, 255.0, 255.0], (body + rim + spec).min(0.62));
        }
    }

    col
}

fn sample_frutiger_night(u: f32, v: f32) -> [f32; 3] {
    // Deep abyssal sapphire -> glowing cyan underwater horizon
    let top = [4.0, 18.0, 42.0];
    let mid = [9.0, 44.0, 86.0];
    let bottom = [10.0, 74.0, 108.0];

    let mut col = if v < 0.55 {
        lerp_rgb(top, mid, v / 0.55)
    } else {
        lerp_rgb(mid, bottom, (v - 0.55) / 0.45)
    };

    // Bioluminescent aqua caustic wave
    let wave = 0.62 + 0.10 * (u * 4.0 + 0.4).sin() - 0.08 * u;
    let dist_w = (v - wave).abs();
    let ribbon = (1.0 - smoothstep(0.0, 0.13, dist_w)) * 0.30;
    col = blend_rgb(col, [56.0, 214.0, 245.0], ribbon);

    let wave2 = 0.80 + 0.06 * (u * 3.1 + 1.4).cos();
    let dist_w2 = (v - wave2).abs();
    let ribbon2 = (1.0 - smoothstep(0.0, 0.10, dist_w2)) * 0.22;
    col = blend_rgb(col, [52.0, 211.0, 153.0], ribbon2);

    // Subtle glowing aqua bubbles
    let bubbles: &[(f32, f32, f32, f32)] = &[
        (0.16, 0.26, 0.10, 0.24),
        (0.82, 0.22, 0.12, 0.26),
        (0.72, 0.76, 0.14, 0.22),
        (0.32, 0.84, 0.09, 0.20),
        (0.90, 0.56, 0.07, 0.24),
    ];
    for &(bx, by, rad, strength) in bubbles {
        let dx = (u - bx) * 1.5;
        let dy = v - by;
        let d = (dx * dx + dy * dy).sqrt();
        if d < rad * 1.3 {
            let body = (1.0 - smoothstep(rad * 0.6, rad, d)) * strength * 0.35;
            let rim = (1.0 - smoothstep(0.0, rad * 0.15, (d - rad * 0.90).abs())) * strength * 1.0;
            let spec_d = ((dx + rad * 0.30).powi(2) + (dy + rad * 0.30).powi(2)).sqrt();
            let spec = (1.0 - smoothstep(0.0, rad * 0.26, spec_d)) * strength * 1.1;
            col = blend_rgb(col, [125.0, 232.0, 255.0], (body + rim + spec).min(0.50));
        }
    }

    col
}

fn sample_frosted_aurora(u: f32, v: f32) -> [f32; 3] {
    // Deep midnight indigo base with ambient modern violet/cyan/pink aurora glows
    let mut col = lerp_rgb([9.0, 11.0, 22.0], [15.0, 18.0, 34.0], v);

    let blobs: &[(f32, f32, f32, [f32; 3], f32)] = &[
        (0.18, 0.18, 0.52, [139.0, 92.0, 246.0], 0.32),
        (0.84, 0.24, 0.48, [56.0, 189.0, 248.0], 0.28),
        (0.64, 0.86, 0.54, [236.0, 72.0, 153.0], 0.22),
        (0.16, 0.82, 0.42, [16.0, 185.0, 129.0], 0.18),
    ];
    for &(bx, by, rad, blob_col, strength) in blobs {
        let d = ((u - bx).powi(2) + (v - by).powi(2)).sqrt();
        let w = (1.0 - smoothstep(0.0, rad, d)).powf(1.6) * strength;
        col = blend_rgb(col, blob_col, w);
    }

    col
}

/// Paints a smooth vertical linear gradient clipped cleanly inside `rect`.
pub fn paint_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    top_color: Color32,
    bottom_color: Color32,
) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top_color);
    mesh.colored_vertex(rect.right_top(), top_color);
    mesh.colored_vertex(rect.right_bottom(), bottom_color);
    mesh.colored_vertex(rect.left_bottom(), bottom_color);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Adds Aero / Frosted glass inner bevel onto a panel or card without washing out foreground text.
pub fn paint_glass_chrome(painter: &egui::Painter, rect: Rect, rounding: f32, s: ThemeSpec) {
    if s.style == SurfaceStyle::FlatStudio {
        return;
    }
    let inner = rect.shrink(1.0);
    if inner.width() <= 2.0 || inner.height() <= 2.0 {
        return;
    }
    if s.glass_inner_bevel != Color32::TRANSPARENT {
        painter.rect_stroke(
            inner,
            Rounding::same((rounding - 1.0).max(0.0)),
            Stroke::new(1.0_f32, s.glass_inner_bevel),
        );
    }
    if s.style == SurfaceStyle::FrutigerAero {
        // Crisp 2px specular top-edge highlight that stays strictly above inner content.
        let inset = (rounding * 0.55).max(3.0);
        if inner.width() > inset * 2.0 + 4.0 {
            let top_rim = Rect::from_min_max(
                pos2(inner.min.x + inset, inner.min.y + 0.5),
                pos2(inner.max.x - inset, inner.min.y + 2.5),
            );
            painter.rect_filled(
                top_rim,
                Rounding::same(1.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, if s.is_light { 190 } else { 78 }),
            );
        }
    }
}

/// Paints a glossy Aqua-gel primary button (in Frutiger Aero) or sleek flat/frosted button.
pub fn styled_primary_button(
    ui: &mut egui::Ui,
    label: &str,
    min_size: Vec2,
    s: ThemeSpec,
) -> egui::Response {
    if s.style != SurfaceStyle::FrutigerAero {
        return ui.add(
            egui::Button::new(
                RichText::new(label)
                    .color(s.accent_text)
                    .size(12.5)
                    .strong(),
            )
            .fill(s.accent)
            .stroke(if s.style == SurfaceStyle::FrostedGlass {
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 58))
            } else {
                Stroke::NONE
            })
            .rounding(Rounding::same(s.button_rounding))
            .min_size(min_size),
        );
    }

    let font_id = egui::FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, s.accent_text);
    let desired = Vec2::new(
        (galley.size().x + 22.0).max(min_size.x),
        min_size.y.max(galley.size().y + 10.0),
    );
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    let painter = ui.painter();
    let r = s.button_rounding;

    // Soft drop shadow
    let shadow_rect = rect.translate(Vec2::new(0.0, 2.0));
    painter.rect_filled(
        shadow_rect,
        Rounding::same(r),
        Color32::from_rgba_unmultiplied(0x03, 0x3D, 0x66, if s.is_light { 42 } else { 85 }),
    );

    // Base rich gel fill (brightens on hover, deepens when pressed)
    let base_fill = if resp.is_pointer_button_down_on() {
        s.accent_bottom
    } else if resp.hovered() {
        s.accent_top
    } else {
        s.accent
    };
    painter.rect_filled(rect, Rounding::same(r), base_fill);

    // Lower darker depth band
    let lower = Rect::from_min_max(pos2(rect.min.x, rect.center().y), rect.max);
    painter.rect_filled(
        lower,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: r,
            se: r,
        },
        Color32::from_rgba_unmultiplied(
            s.accent_bottom.r(),
            s.accent_bottom.g(),
            s.accent_bottom.b(),
            if resp.hovered() { 115 } else { 155 },
        ),
    );

    // Smooth Frutiger Aero upper gloss sheen (soft vertical gradient, no hard mid-text seam)
    let gloss = Rect::from_min_max(
        pos2(rect.min.x + 3.0, rect.min.y + 1.5),
        pos2(rect.max.x - 3.0, rect.min.y + rect.height() * 0.50),
    );
    paint_vertical_gradient(
        painter,
        gloss,
        Color32::from_rgba_unmultiplied(255, 255, 255, if resp.hovered() { 130 } else { 112 }),
        Color32::from_rgba_unmultiplied(255, 255, 255, 16),
    );

    // Bottom aqua rim glow on hover
    if resp.hovered() {
        let glow = Rect::from_min_max(
            pos2(rect.min.x + 5.0, rect.max.y - 3.5),
            pos2(rect.max.x - 5.0, rect.max.y - 1.0),
        );
        painter.rect_filled(
            glow,
            Rounding::same(2.0),
            Color32::from_rgba_unmultiplied(186, 246, 255, 165),
        );
    }

    // Crisp outer glass border + white inner rim
    painter.rect_stroke(
        rect,
        Rounding::same(r),
        Stroke::new(1.0_f32, s.accent_bottom),
    );
    painter.rect_stroke(
        rect.shrink(1.0),
        Rounding::same((r - 1.0).max(1.0)),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 118)),
    );

    // Text with subtle embossed shadow for crispness on gloss
    let text_pos = pos2(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(
        text_pos + Vec2::new(0.0, 1.0),
        ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(12.5),
            Color32::from_rgba_unmultiplied(0, 24, 52, 185),
        ),
        Color32::TRANSPARENT,
    );
    painter.galley(text_pos, galley, s.accent_text);
    resp
}

/// Paints a secondary/glass button styled according to the active design language.
pub fn styled_secondary_button(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    accent_override: Option<Color32>,
    min_size: Vec2,
    s: ThemeSpec,
) -> egui::Response {
    let accent = accent_override.unwrap_or(s.accent);
    let soft = Color32::from_rgba_unmultiplied(
        accent.r(),
        accent.g(),
        accent.b(),
        if s.is_light { 44 } else { 38 },
    );

    if s.style != SurfaceStyle::FrutigerAero {
        let fg = if selected {
            if accent_override.is_some() {
                accent
            } else {
                s.text_primary
            }
        } else {
            s.text_secondary
        };
        return ui.add(
            egui::Button::new(RichText::new(label).color(fg).size(11.8).strong())
                .fill(if selected { soft } else { s.bg_card })
                .stroke(Stroke::new(
                    1.0_f32,
                    if selected { accent } else { s.border_subtle },
                ))
                .rounding(Rounding::same(s.button_rounding))
                .min_size(min_size),
        );
    }

    let font_id = egui::FontId::proportional(11.8);
    let fg = if selected {
        Color32::WHITE
    } else {
        s.text_primary
    };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, fg);
    let desired = Vec2::new(
        (galley.size().x + 18.0).max(min_size.x),
        min_size.y.max(galley.size().y + 8.0),
    );
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    let painter = ui.painter();
    let r = s.button_rounding;

    let fill = if selected {
        accent
    } else if resp.hovered() {
        s.bg_hover
    } else {
        s.bg_card
    };
    painter.rect_filled(rect, Rounding::same(r), fill);

    // Smooth vertical glass sheen behind text
    let gloss = Rect::from_min_max(
        pos2(rect.min.x + 3.0, rect.min.y + 1.5),
        pos2(rect.max.x - 3.0, rect.min.y + rect.height() * 0.50),
    );
    paint_vertical_gradient(
        painter,
        gloss,
        Color32::from_rgba_unmultiplied(
            255,
            255,
            255,
            if selected {
                102
            } else if s.is_light {
                155
            } else {
                44
            },
        ),
        Color32::from_rgba_unmultiplied(255, 255, 255, 8),
    );

    painter.rect_stroke(
        rect,
        Rounding::same(r),
        Stroke::new(1.0_f32, if selected { accent } else { s.border_subtle }),
    );
    if s.glass_inner_bevel != Color32::TRANSPARENT {
        painter.rect_stroke(
            rect.shrink(1.0),
            Rounding::same((r - 1.0).max(1.0)),
            Stroke::new(
                1.0_f32,
                if selected {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 95)
                } else {
                    s.glass_inner_bevel
                },
            ),
        );
    }

    let text_pos = pos2(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, fg);
    resp
}

pub fn draw_platform_badge(ui: &mut egui::Ui, platform: Platform, size: f32, s: ThemeSpec) {
    let p_col = platform_color(platform);
    if s.is_light {
        // Vivid glossy gem badges for high readability on light Aero surfaces
        let fill = match platform {
            Platform::Twitch => Color32::from_rgb(0x7C, 0x3A, 0xED),
            Platform::YouTube => Color32::from_rgb(0xDC, 0x26, 0x26),
            Platform::Kick => Color32::from_rgb(0x16, 0xA3, 0x4A),
        };
        let label = platform.short_label();
        let font_id = egui::FontId::proportional(size);
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_string(), font_id, Color32::WHITE);
        let desired = Vec2::new((galley.size().x + 11.0).max(20.0), galley.size().y + 5.0);
        let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
        let painter = ui.painter();
        let r = 5.0;
        painter.rect_filled(rect, Rounding::same(r), fill);
        let gloss = Rect::from_min_max(
            pos2(rect.min.x + 1.0, rect.min.y + 1.0),
            pos2(rect.max.x - 1.0, rect.center().y),
        );
        painter.rect_filled(
            gloss,
            Rounding {
                nw: r - 1.0,
                ne: r - 1.0,
                sw: 1.0,
                se: 1.0,
            },
            Color32::from_rgba_unmultiplied(255, 255, 255, 58),
        );
        painter.rect_stroke(
            rect,
            Rounding::same(r),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 38)),
        );
        painter.galley(
            pos2(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            Color32::WHITE,
        );
        return;
    }

    let fg = match platform {
        Platform::Twitch => Color32::from_rgb(0xC4, 0xB5, 0xFD),
        Platform::YouTube => Color32::from_rgb(0xFC, 0xA5, 0xA5),
        Platform::Kick => Color32::from_rgb(0x86, 0xEF, 0xAC),
    };
    let bg = Color32::from_rgba_unmultiplied(p_col.r(), p_col.g(), p_col.b(), 46);
    egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(if s.style == SurfaceStyle::FrutigerAero {
            6.0
        } else {
            4.0
        }))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(p_col.r(), p_col.g(), p_col.b(), 125),
        ))
        .inner_margin(egui::Margin::symmetric(5.5, 1.5))
        .show(ui, |ui| {
            ui.label(
                RichText::new(platform.short_label())
                    .color(fg)
                    .strong()
                    .size(size),
            );
        });
}

pub fn draw_role_pill(ui: &mut egui::Ui, label: &str, color: Color32, size: f32, s: ThemeSpec) {
    if s.is_light {
        let fill = if label == "HOST" {
            Color32::from_rgb(0xB4, 0x53, 0x09)
        } else {
            Color32::from_rgb(0x15, 0x80, 0x3D)
        };
        egui::Frame::none()
            .fill(fill)
            .rounding(Rounding::same(5.0))
            .inner_margin(egui::Margin::symmetric(5.0, 1.5))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(label)
                        .color(Color32::WHITE)
                        .strong()
                        .size(size),
                );
            });
        return;
    }

    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 34);
    egui::Frame::none()
        .fill(bg)
        .rounding(Rounding::same(4.5))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80),
        ))
        .inner_margin(egui::Margin::symmetric(5.0, 1.0))
        .show(ui, |ui| {
            ui.label(RichText::new(label).color(color).strong().size(size));
        });
}

/// Vector icon drawn cleanly with `egui::Painter` so no ASCII glyphs or emoji fonts are needed.
#[derive(Clone, Copy)]
pub enum NavIcon {
    Chat,
    Stats,
    Settings,
    CollapseLeft,
    ExpandRight,
    SendArrow,
}

pub fn paint_vector_icon(painter: &egui::Painter, rect: Rect, icon: NavIcon, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.6_f32, color);
    match icon {
        NavIcon::Chat => {
            let bubble = Rect::from_center_size(c - Vec2::new(0.0, 1.0), Vec2::new(13.0, 10.0));
            painter.rect_stroke(bubble, Rounding::same(3.0), stroke);
            painter.line_segment(
                [
                    pos2(bubble.min.x + 3.0, bubble.max.y),
                    pos2(bubble.min.x + 2.0, bubble.max.y + 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(bubble.min.x + 2.0, bubble.max.y + 3.0),
                    pos2(bubble.min.x + 6.5, bubble.max.y),
                ],
                stroke,
            );
        }
        NavIcon::Stats => {
            let base_y = c.y + 5.5;
            for (dx, h) in [(-4.5, 5.5), (0.0, 10.5), (4.5, 7.5)] {
                let bar = Rect::from_min_max(
                    pos2(c.x + dx - 1.5, base_y - h),
                    pos2(c.x + dx + 1.5, base_y),
                );
                painter.rect_filled(bar, Rounding::same(1.2), color);
            }
        }
        NavIcon::Settings => {
            painter.circle_stroke(c, 4.4, stroke);
            painter.circle_filled(c, 1.7, color);
            for i in 0..6 {
                let a = (i as f32) * std::f32::consts::TAU / 6.0;
                let p0 = pos2(c.x + a.cos() * 4.5, c.y + a.sin() * 4.5);
                let p1 = pos2(c.x + a.cos() * 6.5, c.y + a.sin() * 6.5);
                painter.line_segment([p0, p1], stroke);
            }
        }
        NavIcon::CollapseLeft => {
            painter.line_segment([pos2(c.x + 2.5, c.y - 4.0), pos2(c.x - 2.0, c.y)], stroke);
            painter.line_segment([pos2(c.x - 2.0, c.y), pos2(c.x + 2.5, c.y + 4.0)], stroke);
        }
        NavIcon::ExpandRight => {
            painter.line_segment([pos2(c.x - 2.0, c.y - 4.0), pos2(c.x + 2.5, c.y)], stroke);
            painter.line_segment([pos2(c.x + 2.5, c.y), pos2(c.x - 2.0, c.y + 4.0)], stroke);
        }
        NavIcon::SendArrow => {
            painter.line_segment([pos2(c.x - 5.0, c.y), pos2(c.x + 4.0, c.y)], stroke);
            painter.line_segment([pos2(c.x + 0.5, c.y - 4.0), pos2(c.x + 4.5, c.y)], stroke);
            painter.line_segment([pos2(c.x + 0.5, c.y + 4.0), pos2(c.x + 4.5, c.y)], stroke);
        }
    }
}

/// Visual theme card used in the Settings → Appearance tab.
pub fn draw_theme_preview_card(
    ui: &mut egui::Ui,
    candidate: UiTheme,
    name: &str,
    subtitle: &str,
    selected: bool,
    active_spec: ThemeSpec,
) -> bool {
    let cand = spec_for(candidate);
    let desired = Vec2::new(118.0, 72.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    let painter = ui.painter();
    let r = active_spec.card_rounding.min(10.0);

    let bg = if selected {
        active_spec.accent_soft
    } else if resp.hovered() {
        active_spec.bg_hover
    } else {
        active_spec.bg_card
    };
    painter.rect_filled(rect, Rounding::same(r), bg);

    // Mini visual preview strip at top of card
    let strip = Rect::from_min_max(
        pos2(rect.min.x + 6.0, rect.min.y + 6.0),
        pos2(rect.max.x - 6.0, rect.min.y + 34.0),
    );
    let [c0, c1, c2] = cand.preview_swatches;
    painter.rect_filled(strip, Rounding::same(6.0), c0);
    let inner_strip = strip.shrink(1.0);
    paint_vertical_gradient(painter, inner_strip, c0, c1);

    // Mini glossy sheen + accent pill inside preview
    if cand.style == SurfaceStyle::FrutigerAero {
        let gloss = Rect::from_min_max(
            inner_strip.min,
            pos2(inner_strip.max.x, inner_strip.center().y),
        );
        painter.rect_filled(
            gloss,
            Rounding {
                nw: 5.0,
                ne: 5.0,
                sw: 1.0,
                se: 1.0,
            },
            Color32::from_rgba_unmultiplied(255, 255, 255, if cand.is_light { 125 } else { 52 }),
        );
        // Tiny decorative bubble dot
        painter.circle_stroke(
            pos2(inner_strip.max.x - 14.0, inner_strip.min.y + 10.0),
            4.5,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 175)),
        );
    }
    let pill = Rect::from_min_size(
        pos2(inner_strip.min.x + 6.0, inner_strip.max.y - 10.0),
        Vec2::new(28.0, 6.0),
    );
    painter.rect_filled(pill, Rounding::same(3.0), c2);

    painter.rect_stroke(
        strip,
        Rounding::same(6.0),
        Stroke::new(1.0_f32, cand.border_subtle),
    );

    // Title & subtitle
    painter.text(
        pos2(rect.min.x + 8.0, rect.min.y + 46.0),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(11.8),
        active_spec.text_primary,
    );
    painter.text(
        pos2(rect.min.x + 8.0, rect.min.y + 61.0),
        egui::Align2::LEFT_CENTER,
        subtitle,
        egui::FontId::proportional(9.8),
        active_spec.text_muted,
    );

    let border_col = if selected {
        active_spec.accent
    } else if resp.hovered() {
        active_spec.border_subtle
    } else {
        active_spec.border_hairline
    };
    painter.rect_stroke(
        rect,
        Rounding::same(r),
        Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, border_col),
    );

    resp.clicked()
}
