use std::f32::consts::TAU;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SAMPLE_RATE: u32 = 22_050;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundAlertKind {
    Donation,
    Highlight,
}

struct SoundState {
    pending: Option<(SoundAlertKind, f32)>,
    volume: f32,
    cooldown: Duration,
    last_played: Option<Instant>,
    shutdown: bool,
}

pub struct SoundWorker {
    shared: Arc<(Mutex<SoundState>, Condvar)>,
}

impl SoundWorker {
    pub fn spawn() -> Self {
        let shared = Arc::new((
            Mutex::new(SoundState {
                pending: None,
                volume: 0.7,
                cooldown: Duration::from_secs(3),
                last_played: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let worker_shared = shared.clone();

        thread::spawn(move || {
            let wav_path = alert_wav_path();
            let (lock, cvar) = &*worker_shared;
            loop {
                let job = {
                    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                    while st.pending.is_none() && !st.shutdown {
                        st = cvar.wait(st).unwrap_or_else(|e| e.into_inner());
                    }
                    if st.shutdown {
                        break;
                    }
                    st.pending.take()
                };

                if let Some((kind, volume)) = job {
                    let wav = synthesize_chime_wav(kind, volume);
                    if fs::write(&wav_path, &wav).is_ok() {
                        play_wav_file(&wav_path);
                    }
                }
            }
            let _ = fs::remove_file(&wav_path);
        });

        Self { shared }
    }

    pub fn set_volume(&self, volume: f32) {
        let (lock, _) = &*self.shared;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.7
        };
    }

    pub fn set_cooldown_secs(&self, secs: u16) {
        let (lock, _) = &*self.shared;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.cooldown = Duration::from_secs(u64::from(secs.min(60)));
    }

    /// Triggers an alert chime if cooldown has elapsed (or immediately when `force` is true).
    pub fn trigger(&self, kind: SoundAlertKind, force: bool) -> bool {
        let (lock, cvar) = &*self.shared;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if !force {
            if let Some(last) = st.last_played {
                if now.saturating_duration_since(last) < st.cooldown {
                    return false;
                }
            }
        }
        st.last_played = Some(now);
        st.pending = Some((kind, st.volume));
        cvar.notify_one();
        true
    }
}

impl Drop for SoundWorker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        st.shutdown = true;
        st.pending = None;
        cvar.notify_all();
    }
}

fn alert_wav_path() -> PathBuf {
    std::env::temp_dir().join(format!("multichat_viewer_alert_{}.wav", std::process::id()))
}

/// Synthesizes a 16-bit mono PCM WAV chime in memory (zero external audio dependencies).
pub fn synthesize_chime_wav(kind: SoundAlertKind, volume: f32) -> Vec<u8> {
    let gain = if volume.is_finite() {
        volume.clamp(0.0, 1.0)
    } else {
        0.7
    } * 0.35;

    let notes: &[(f32, f32)] = match kind {
        // Warm ascending triad (C5 -> E5 -> G5) for donations & subscriptions.
        SoundAlertKind::Donation => &[(523.25, 0.11), (659.25, 0.11), (783.99, 0.18)],
        // Crisp two-tone ping (A5 -> C#6) for highlighted keywords.
        SoundAlertKind::Highlight => &[(880.0, 0.09), (1108.73, 0.14)],
    };

    let mut samples: Vec<i16> = Vec::new();
    for &(freq, dur_secs) in notes {
        let count = (SAMPLE_RATE as f32 * dur_secs) as usize;
        for i in 0..count {
            let t = i as f32 / SAMPLE_RATE as f32;
            let progress = i as f32 / count.max(1) as f32;
            // Smooth 8ms attack and exponential release to avoid clicks.
            let attack = (t / 0.008).min(1.0);
            let release = (1.0 - progress).powf(1.8);
            let env = attack * release;
            let tone = (TAU * freq * t).sin() + 0.25 * (TAU * freq * 2.0 * t).sin();
            let sample = (tone * env * gain * i16::MAX as f32)
                .clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            samples.push(sample);
        }
    }

    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

#[cfg(target_os = "windows")]
fn play_wav_file(path: &PathBuf) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            "(New-Object Media.SoundPlayer $env:MULTICHAT_WAV).PlaySync()",
        ])
        .env("MULTICHAT_WAV", path)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "macos")]
fn play_wav_file(path: &PathBuf) {
    let _ = Command::new("afplay")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn play_wav_file(path: &PathBuf) {
    let ok = Command::new("paplay")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = Command::new("aplay")
            .args(["-q"])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_valid_pcm_wav_and_respects_volume() {
        let donation_wav = synthesize_chime_wav(SoundAlertKind::Donation, 0.8);
        assert_eq!(&donation_wav[0..4], b"RIFF");
        assert_eq!(&donation_wav[8..12], b"WAVE");
        assert_eq!(&donation_wav[36..40], b"data");
        let data_len = u32::from_le_bytes(donation_wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(donation_wav.len(), 44 + data_len);
        assert!(donation_wav[44..].iter().any(|&b| b != 0));

        let muted_wav = synthesize_chime_wav(SoundAlertKind::Highlight, 0.0);
        assert!(muted_wav[44..].iter().all(|&b| b == 0));
    }

    #[test]
    fn cooldown_blocks_rapid_triggers_unless_forced() {
        let state = Mutex::new(SoundState {
            pending: None,
            volume: 0.5,
            cooldown: Duration::from_secs(10),
            last_played: None,
            shutdown: true,
        });
        let worker = SoundWorker {
            shared: Arc::new((state, Condvar::new())),
        };
        assert!(worker.trigger(SoundAlertKind::Donation, false));
        assert!(!worker.trigger(SoundAlertKind::Donation, false));
        assert!(worker.trigger(SoundAlertKind::Highlight, true));
    }
}
