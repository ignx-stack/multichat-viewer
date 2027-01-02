use egui::ColorImage;
use jiff::ZonedDateTime;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Twitch,
    YouTube,
    Kick,
    TikTok,
}

impl Platform {
    pub fn as_str(&self) -> &'static str {
        match self {
            Platform::Twitch => "twitch",
            Platform::YouTube => "youtube",
            Platform::Kick => "kick",
            Platform::TikTok => "tiktok",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Platform::Twitch => "TW",
            Platform::YouTube => "YT",
            Platform::Kick => "K",
            Platform::TikTok => "TT",
        }
    }
}

#[derive(Debug, Clone)]
pub struct EmoteData {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub enum MessageToken {
    Text(String),
    Emote(EmoteData),
}

#[derive(Debug, Clone)]
pub struct ReplyTo {
    pub user: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub platform: Platform,
    pub author_name: String,
    pub author_color: String,
    pub is_owner: bool,
    pub is_moderator: bool,
    pub tokens: Vec<MessageToken>,
    pub raw_text: String,
    pub timestamp: ZonedDateTime,
    pub is_donation: bool,
    pub donation_text: Option<String>,
    pub reply_to: Option<ReplyTo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamStatus {
    Connecting,
    Connected,
    Error(String),
    Disconnected,
}

#[derive(Debug, Clone)]
pub struct ConnectedStream {
    pub id: String,
    pub platform: Platform,
    pub channel_name: String,
    pub url: String,
    pub status: StreamStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Es,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObsOverlayTheme {
    #[default]
    Neon,
    Minimal,
    Compact,
    FrutigerAero,
    AquaNight,
    FrostedAurora,
}

impl ObsOverlayTheme {
    pub fn as_str(&self) -> &'static str {
        match self {
            ObsOverlayTheme::Neon => "neon",
            ObsOverlayTheme::Minimal => "minimal",
            ObsOverlayTheme::Compact => "compact",
            ObsOverlayTheme::FrutigerAero => "frutiger_aero",
            ObsOverlayTheme::AquaNight => "aqua_night",
            ObsOverlayTheme::FrostedAurora => "frosted_aurora",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiTheme {
    #[default]
    NeonViolet,
    MidnightSlate,
    CyberEmerald,
    HighContrast,
    FrutigerAero,
    FrutigerAquaNight,
    FrostedAurora,
}

impl UiTheme {
    pub const ALL: [UiTheme; 7] = [
        UiTheme::NeonViolet,
        UiTheme::MidnightSlate,
        UiTheme::CyberEmerald,
        UiTheme::HighContrast,
        UiTheme::FrutigerAero,
        UiTheme::FrutigerAquaNight,
        UiTheme::FrostedAurora,
    ];

    pub fn from_cli_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "neon" | "neon_violet" => Some(UiTheme::NeonViolet),
            "slate" | "midnight_slate" => Some(UiTheme::MidnightSlate),
            "emerald" | "cyber_emerald" => Some(UiTheme::CyberEmerald),
            "contrast" | "high_contrast" => Some(UiTheme::HighContrast),
            "aero" | "frutiger" | "frutiger_aero" => Some(UiTheme::FrutigerAero),
            "aqua" | "aqua_night" | "frutiger_aqua_night" => Some(UiTheme::FrutigerAquaNight),
            "aurora" | "glass" | "frosted_aurora" => Some(UiTheme::FrostedAurora),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: Language,
    pub ui_theme: UiTheme,
    pub sidebar_collapsed: bool,
    pub compact_mode: bool,
    pub always_on_top: bool,
    pub opacity: f32,
    pub tts_enabled: bool,
    pub tts_donations_only: bool,
    pub tts_rate: f32,
    pub tts_volume: f32,
    pub sound_alerts_enabled: bool,
    pub sound_alert_donations: bool,
    pub sound_alert_highlights: bool,
    pub sound_alert_volume: f32,
    pub sound_alert_cooldown_secs: u16,
    pub font_size: f32,
    pub highlight_words: String,
    pub ignore_bot_commands: bool,
    pub show_timestamps: bool,
    pub muted_users: Vec<String>,
    pub obs_overlay_enabled: bool,
    pub obs_overlay_port: u16,
    pub obs_overlay_theme: ObsOverlayTheme,
    pub obs_overlay_fade_secs: u16,
    pub obs_overlay_font_size: u16,
    pub obs_overlay_show_badges: bool,
    pub obs_overlay_show_timestamps: bool,
    pub obs_overlay_align_top: bool,
    pub obs_overlay_donations_only: bool,
    pub obs_overlay_platform: Option<Platform>,
    pub animate_emotes: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            ui_theme: UiTheme::default(),
            sidebar_collapsed: false,
            compact_mode: false,
            always_on_top: false,
            opacity: 1.0,
            tts_enabled: false,
            tts_donations_only: false,
            tts_rate: 1.0,
            tts_volume: 1.0,
            sound_alerts_enabled: false,
            sound_alert_donations: true,
            sound_alert_highlights: true,
            sound_alert_volume: 0.7,
            sound_alert_cooldown_secs: 3,
            font_size: 14.0,
            highlight_words: String::new(),
            ignore_bot_commands: false,
            show_timestamps: true,
            muted_users: Vec::new(),
            obs_overlay_enabled: false,
            obs_overlay_port: 8787,
            obs_overlay_theme: ObsOverlayTheme::default(),
            obs_overlay_fade_secs: 0,
            obs_overlay_font_size: 16,
            obs_overlay_show_badges: true,
            obs_overlay_show_timestamps: false,
            obs_overlay_align_top: false,
            obs_overlay_donations_only: false,
            obs_overlay_platform: None,
            animate_emotes: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamPreset {
    pub name: String,
    pub urls: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedState {
    pub settings: AppSettings,
    pub saved_streams: Vec<String>,
    pub presets: Vec<StreamPreset>,
}

pub struct EmoteFrame {
    pub image: ColorImage,
    pub delay_ms: u32,
}

pub enum AppEvent {
    Message(ChatMessage),
    Status {
        stream_id: String,
        status: StreamStatus,
    },
    Metadata {
        stream_id: String,
        channel_name: Option<String>,
        twitch_user_id: Option<String>,
    },
    EmoteImageLoaded {
        url: String,
        frames: Option<Vec<EmoteFrame>>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_state_is_backwards_compatible_with_legacy_config() {
        let legacy_json = r#"{"settings":{"always_on_top":true,"opacity":0.8},"saved_streams":["https://twitch.tv/ibai"]}"#;
        let state: PersistedState = serde_json::from_str(legacy_json).expect("legacy config");
        assert!(state.settings.always_on_top);
        assert_eq!(state.saved_streams.len(), 1);
        assert!(state.presets.is_empty());
        assert!(state.settings.animate_emotes);
        assert!(!state.settings.sidebar_collapsed);
        assert_eq!(state.settings.obs_overlay_port, 8787);
    }

    #[test]
    fn serializes_and_parses_new_design_themes() {
        let json = r#"{"settings":{"ui_theme":"frutiger_aero","obs_overlay_theme":"frutiger_aero","sidebar_collapsed":true}}"#;
        let state: PersistedState = serde_json::from_str(json).expect("new themes config");
        assert_eq!(state.settings.ui_theme, UiTheme::FrutigerAero);
        assert_eq!(
            state.settings.obs_overlay_theme,
            ObsOverlayTheme::FrutigerAero
        );
        assert!(state.settings.sidebar_collapsed);
        assert_eq!(
            UiTheme::from_cli_str("frutiger_aero"),
            Some(UiTheme::FrutigerAero)
        );
        assert_eq!(
            UiTheme::from_cli_str("frutiger_aqua_night"),
            Some(UiTheme::FrutigerAquaNight)
        );
        assert_eq!(
            UiTheme::from_cli_str("frosted_aurora"),
            Some(UiTheme::FrostedAurora)
        );
    }
}
