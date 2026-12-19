use chrono::{DateTime, Local};
use egui::ColorImage;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Twitch,
    YouTube,
    Kick,
}

impl Platform {
    pub fn as_str(&self) -> &'static str {
        match self {
            Platform::Twitch => "twitch",
            Platform::YouTube => "youtube",
            Platform::Kick => "kick",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Platform::Twitch => "TW",
            Platform::YouTube => "YT",
            Platform::Kick => "K",
        }
    }
}

#[derive(Debug, Clone)]
pub struct EmoteData {
    #[allow(dead_code)]
    pub id: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub enum MessageToken {
    Text(String),
    Emote(EmoteData),
}

#[derive(Debug, Clone)]
pub struct BadgeData {
    #[allow(dead_code)]
    pub badge_type: String,
    #[allow(dead_code)]
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct ReplyTo {
    pub user: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    #[allow(dead_code)]
    pub id: String,
    pub platform: Platform,
    #[allow(dead_code)]
    pub channel: String,
    pub author_name: String,
    pub author_color: String,
    #[allow(dead_code)]
    pub badges: Vec<BadgeData>,
    pub is_owner: bool,
    pub is_moderator: bool,
    #[allow(dead_code)]
    pub is_subscriber: bool,
    pub tokens: Vec<MessageToken>,
    pub raw_text: String,
    pub timestamp: DateTime<Local>,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub always_on_top: bool,
    pub opacity: f32,
    pub tts_enabled: bool,
    pub tts_donations_only: bool,
    pub font_size: f32,
    pub highlight_words: String,
    pub ignore_bot_commands: bool,
    pub show_timestamps: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            always_on_top: false,
            opacity: 1.0,
            tts_enabled: false,
            tts_donations_only: false,
            font_size: 14.0,
            highlight_words: String::new(),
            ignore_bot_commands: false,
            show_timestamps: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedState {
    pub settings: AppSettings,
    pub saved_streams: Vec<String>,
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
        image: Option<ColorImage>,
    },
}
