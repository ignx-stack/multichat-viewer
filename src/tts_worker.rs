use std::sync::mpsc::{self, SyncSender};
use std::thread;

const MAX_TTS_QUEUE: usize = 32;
const MAX_TTS_CHARS: usize = 240;

#[derive(Clone)]
pub struct TtsWorker {
    tx: SyncSender<String>,
}

impl TtsWorker {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::sync_channel::<String>(MAX_TTS_QUEUE);
        thread::spawn(move || {
            let mut engine = match tts::Tts::default() {
                Ok(t) => t,
                Err(_) => return,
            };
            while let Ok(text) = rx.recv() {
                let _ = engine.speak(text, false);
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
            let _ = self.tx.try_send(sanitized);
        }
    }
}
