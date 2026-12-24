use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

const MAX_TTS_QUEUE: usize = 32;
const MAX_TTS_CHARS: usize = 240;

#[derive(Default)]
struct TtsQueueState {
    messages: VecDeque<String>,
    pending_rate: Option<f32>,
    pending_volume: Option<f32>,
    stop_requested: bool,
}

#[derive(Clone)]
pub struct TtsWorker {
    state: Arc<(Mutex<TtsQueueState>, Condvar)>,
}

fn map_rate_multiplier(multiplier: f32, min: f32, normal: f32, max: f32) -> f32 {
    let m = if multiplier.is_finite() {
        multiplier.clamp(0.5, 2.0)
    } else {
        1.0
    };
    if m <= 1.0 {
        let t = (m - 0.5) / 0.5;
        min + (normal - min) * t
    } else {
        let t = (m - 1.0) / 1.0;
        normal + (max - normal) * t
    }
}

fn map_volume_unit(volume: f32, min: f32, max: f32) -> f32 {
    let v = if volume.is_finite() {
        volume.clamp(0.0, 1.0)
    } else {
        1.0
    };
    min + (max - min) * v
}

/// Strips control characters and XML/SSML angle-bracket tags as defense-in-depth
/// against speech engines that interpret markup.
fn sanitize_tts_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(MAX_TTS_CHARS));
    let mut in_tag = false;
    for c in text.chars() {
        if out.chars().count() >= MAX_TTS_CHARS {
            break;
        }
        if c == '<' {
            in_tag = true;
            continue;
        }
        if c == '>' {
            in_tag = false;
            continue;
        }
        if in_tag || c.is_control() {
            continue;
        }
        out.push(c);
    }
    out
}

impl TtsWorker {
    pub fn spawn() -> Self {
        let state = Arc::new((Mutex::new(TtsQueueState::default()), Condvar::new()));
        let worker_state = state.clone();

        thread::spawn(move || {
            let mut engine = match tts::Tts::default() {
                Ok(t) => t,
                Err(_) => return,
            };
            let (lock, cvar) = &*worker_state;
            loop {
                let (stop, rate, volume, next_msg) = {
                    let mut guard = match lock.lock() {
                        Ok(g) => g,
                        Err(_) => return,
                    };
                    while !guard.stop_requested
                        && guard.pending_rate.is_none()
                        && guard.pending_volume.is_none()
                        && guard.messages.is_empty()
                    {
                        guard = match cvar.wait(guard) {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                    }
                    let stop = std::mem::take(&mut guard.stop_requested);
                    let rate = guard.pending_rate.take();
                    let volume = guard.pending_volume.take();
                    let next_msg = if stop {
                        guard.messages.clear();
                        None
                    } else {
                        guard.messages.pop_front()
                    };
                    (stop, rate, volume, next_msg)
                };

                if stop {
                    let _ = engine.stop();
                }
                if let Some(multiplier) = rate {
                    let mapped = map_rate_multiplier(
                        multiplier,
                        engine.min_rate(),
                        engine.normal_rate(),
                        engine.max_rate(),
                    );
                    let _ = engine.set_rate(mapped);
                }
                if let Some(vol) = volume {
                    let mapped = map_volume_unit(vol, engine.min_volume(), engine.max_volume());
                    let _ = engine.set_volume(mapped);
                }
                if let Some(text) = next_msg {
                    let _ = engine.speak(text, false);
                }
            }
        });

        Self { state }
    }

    pub fn speak(&self, text: String) {
        let sanitized = sanitize_tts_text(&text);
        if sanitized.trim().is_empty() {
            return;
        }
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            if guard.messages.len() < MAX_TTS_QUEUE {
                guard.messages.push_back(sanitized);
                cvar.notify_one();
            }
        }
    }

    pub fn set_rate(&self, multiplier: f32) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.pending_rate = Some(multiplier);
            cvar.notify_one();
        }
    }

    pub fn set_volume(&self, volume: f32) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.pending_volume = Some(volume);
            cvar.notify_one();
        }
    }

    pub fn stop(&self) {
        let (lock, cvar) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            guard.messages.clear();
            guard.stop_requested = true;
            cvar.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_tts_rate_and_volume_within_engine_bounds() {
        assert!((map_rate_multiplier(1.0, 0.5, 1.0, 2.0) - 1.0).abs() < 1e-5);
        assert!((map_rate_multiplier(0.5, -10.0, 0.0, 10.0) - (-10.0)).abs() < 1e-5);
        assert!((map_rate_multiplier(2.0, -10.0, 0.0, 10.0) - 10.0).abs() < 1e-5);
        assert!((map_volume_unit(0.5, 0.0, 100.0) - 50.0).abs() < 1e-5);
        assert!((map_volume_unit(1.5, 0.0, 1.0) - 1.0).abs() < 1e-5);
        assert!((map_rate_multiplier(f32::NAN, 0.5, 1.0, 2.0) - 1.0).abs() < 1e-5);
        assert!((map_volume_unit(f32::NAN, 0.0, 1.0) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn strips_ssml_tags_and_control_chars_from_tts_text() {
        assert_eq!(
            sanitize_tts_text("Hola <pitch middle=\"+50\">mundo</pitch>\n\r!"),
            "Hola mundo!"
        );
    }

    #[test]
    fn stop_always_clears_full_queue() {
        let state = Arc::new((Mutex::new(TtsQueueState::default()), Condvar::new()));
        let worker = TtsWorker { state };
        for i in 0..MAX_TTS_QUEUE {
            worker.speak(format!("msg {i}"));
        }
        worker.stop();
        let guard = worker.state.0.lock().unwrap();
        assert!(guard.messages.is_empty());
        assert!(guard.stop_requested);
    }
}
