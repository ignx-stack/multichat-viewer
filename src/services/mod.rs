pub mod kick;
pub mod tiktok;
pub mod twitch;
pub mod youtube;

use crate::emotes::EmoteStore;
use crate::types::{AppEvent, ChatMessage, Platform};
use std::time::Duration;
use tokio::sync::{mpsc, watch};

pub const INITIAL_RECONNECT_DELAY: Duration = Duration::from_secs(2);
pub const MAX_RECONNECT_DELAY: Duration = Duration::from_secs(30);
const RESERVED_CONTROL_SLOTS: usize = 64;

/// Sends a chat message only while control-event headroom remains in the bounded channel.
pub fn send_chat_message(tx: &mpsc::Sender<AppEvent>, msg: ChatMessage) {
    if tx.capacity() > RESERVED_CONTROL_SLOTS {
        let _ = tx.try_send(AppEvent::Message(msg));
    }
}

pub fn next_backoff(current: Duration) -> Duration {
    current.saturating_mul(2).min(MAX_RECONNECT_DELAY)
}

/// Sleeps for `delay` or returns `true` immediately if cancellation is signaled.
pub async fn sleep_or_cancel(delay: Duration, cancel_rx: &mut watch::Receiver<bool>) -> bool {
    if *cancel_rx.borrow() {
        return true;
    }
    tokio::select! {
        _ = cancel_rx.changed() => *cancel_rx.borrow(),
        _ = tokio::time::sleep(delay) => *cancel_rx.borrow(),
    }
}

pub fn spawn_service(
    platform: Platform,
    channel: String,
    stream_id: String,
    tx: mpsc::Sender<AppEvent>,
    ctx: egui::Context,
    emotes: EmoteStore,
) -> watch::Sender<bool> {
    let (cancel_tx, cancel_rx) = watch::channel(false);

    tokio::spawn(async move {
        match platform {
            Platform::Twitch => twitch::run(channel, stream_id, tx, cancel_rx, ctx, emotes).await,
            Platform::Kick => kick::run(channel, stream_id, tx, cancel_rx, ctx, emotes).await,
            Platform::YouTube => youtube::run(channel, stream_id, tx, cancel_rx, ctx, emotes).await,
            Platform::TikTok => tiktok::run(channel, stream_id, tx, cancel_rx, ctx, emotes).await,
        }
    });

    cancel_tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_doubles_and_caps_at_max() {
        let mut d = INITIAL_RECONNECT_DELAY;
        assert_eq!(d, Duration::from_secs(2));
        d = next_backoff(d);
        assert_eq!(d, Duration::from_secs(4));
        d = next_backoff(d);
        assert_eq!(d, Duration::from_secs(8));
        d = next_backoff(d);
        assert_eq!(d, Duration::from_secs(16));
        d = next_backoff(d);
        assert_eq!(d, MAX_RECONNECT_DELAY);
        d = next_backoff(d);
        assert_eq!(d, MAX_RECONNECT_DELAY);
    }
}
