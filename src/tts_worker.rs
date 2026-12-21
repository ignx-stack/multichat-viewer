use std::sync::mpsc::{self, SyncSender};
use std::thread;

const MAX_TTS_QUEUE: usize = 32;
const MAX_TTS_CHARS: usize = 240;

enum TtsCommand {
    Speak(String),
    SetRate(f32),
    SetVolume(f32),
    Stop,
}

#[derive(Clone)]
pub struct TtsWorker {
    tx: SyncSender<TtsCommand>,
}

fn map_rate_multiplier(multiplier: f32, min: f32, normal: f32, max: f32) -> f32 {
    let m = multiplier.clamp(0.5, 2.0);
    if m <= 1.0 {
        let t = (m - 0.5) / 0.5;
        min + (normal - min) * t
    } else {
        let t = (m - 1.0) / 1.0;
        normal + (max - normal) * t
    }
}

fn map_volume_unit(volume: f32, min: f32, max: f32) -> f32 {
    let v = volume.clamp(0.0, 1.0);
    min + (max - min) * v
}

impl TtsWorker {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::sync_channel::<TtsCommand>(MAX_TTS_QUEUE);
        thread::spawn(move || {
            let mut engine = match tts::Tts::default() {
                Ok(t) => t,
                Err(_) => return,
            };
            while let Ok(cmd) = rx.recv() {
                match cmd {
                    TtsCommand::Speak(text) => {
                        let _ = engine.speak(text, false);
                    }
                    TtsCommand::SetRate(multiplier) => {
                        let rate = map_rate_multiplier(
                            multiplier,
                            engine.min_rate(),
                            engine.normal_rate(),
                            engine.max_rate(),
                        );
                        let _ = engine.set_rate(rate);
                    }
                    TtsCommand::SetVolume(vol) => {
                        let mapped = map_volume_unit(vol, engine.min_volume(), engine.max_volume());
                        let _ = engine.set_volume(mapped);
                    }
                    TtsCommand::Stop => {
                        while rx.try_recv().is_ok() {}
                        let _ = engine.stop();
                    }
                }
            }
        });
        Self { tx }
    }

    pub fn speak(&self, text: String) {
        let sanitized: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_TTS_CHARS)
            .collect();
        if !sanitized.trim().is_empty() {
            let _ = self.tx.try_send(TtsCommand::Speak(sanitized));
        }
    }

    pub fn set_rate(&self, multiplier: f32) {
        let _ = self.tx.try_send(TtsCommand::SetRate(multiplier));
    }

    pub fn set_volume(&self, volume: f32) {
        let _ = self.tx.try_send(TtsCommand::SetVolume(volume));
    }

    pub fn stop(&self) {
        let _ = self.tx.try_send(TtsCommand::Stop);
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
    }
}
