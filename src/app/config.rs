use std::fs;
use std::path::PathBuf;

use super::MAX_SAVED_STREAMS;
use crate::types::PersistedState;
pub(super) fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("multichat-viewer-rust").join("config.json"))
}

pub(super) fn sanitize_loaded_state(mut state: PersistedState) -> PersistedState {
    let s = &mut state.settings;
    s.opacity = if s.opacity.is_finite() {
        s.opacity.clamp(0.2, 1.0)
    } else {
        1.0
    };
    s.tts_rate = if s.tts_rate.is_finite() {
        s.tts_rate.clamp(0.5, 2.0)
    } else {
        1.0
    };
    s.tts_volume = if s.tts_volume.is_finite() {
        s.tts_volume.clamp(0.0, 1.0)
    } else {
        1.0
    };
    s.sound_alert_volume = if s.sound_alert_volume.is_finite() {
        s.sound_alert_volume.clamp(0.0, 1.0)
    } else {
        0.7
    };
    s.sound_alert_cooldown_secs = s.sound_alert_cooldown_secs.min(60);
    s.font_size = if s.font_size.is_finite() {
        s.font_size.clamp(11.0, 24.0)
    } else {
        14.0
    };
    s.obs_overlay_port = s.obs_overlay_port.max(1024);
    s.obs_overlay_fade_secs = s.obs_overlay_fade_secs.min(300);
    s.obs_overlay_font_size = s.obs_overlay_font_size.clamp(12, 32);
    state.saved_streams.truncate(MAX_SAVED_STREAMS);
    state
}

pub(super) fn load_state() -> PersistedState {
    if let Some(path) = config_path() {
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(state) = serde_json::from_str::<PersistedState>(&text) {
                return sanitize_loaded_state(state);
            }
        }
    }
    PersistedState::default()
}

pub(super) fn save_state(state: &PersistedState) {
    if let Some(path) = config_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let tmp_path = path.with_extension("json.tmp");
            if fs::write(&tmp_path, &json).is_ok() && fs::rename(&tmp_path, &path).is_err() {
                let _ = fs::write(&path, &json);
                let _ = fs::remove_file(&tmp_path);
            }
        }
    }
}

#[cfg(test)]
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_loaded_state_clamps_bounds_and_handles_non_finite() {
        let mut state = PersistedState::default();
        state.settings.opacity = f32::NAN;
        state.settings.tts_rate = 99.0;
        state.settings.tts_volume = -5.0;
        state.settings.sound_alert_volume = f32::NAN;
        state.settings.sound_alert_cooldown_secs = 999;
        state.settings.font_size = f32::INFINITY;
        state.settings.obs_overlay_port = 80;
        state.settings.obs_overlay_fade_secs = 9999;
        state.settings.obs_overlay_font_size = 4;
        state.saved_streams = (0..50)
            .map(|i| format!("https://twitch.tv/ch{i}"))
            .collect();

        let sanitized = sanitize_loaded_state(state);
        assert_eq!(sanitized.settings.opacity, 1.0);
        assert_eq!(sanitized.settings.tts_rate, 2.0);
        assert_eq!(sanitized.settings.tts_volume, 0.0);
        assert_eq!(sanitized.settings.sound_alert_volume, 0.7);
        assert_eq!(sanitized.settings.sound_alert_cooldown_secs, 60);
        assert_eq!(sanitized.settings.font_size, 14.0);
        assert_eq!(sanitized.settings.obs_overlay_port, 1024);
        assert_eq!(sanitized.settings.obs_overlay_fade_secs, 300);
        assert_eq!(sanitized.settings.obs_overlay_font_size, 12);
        assert_eq!(sanitized.saved_streams.len(), MAX_SAVED_STREAMS);
    }
}
