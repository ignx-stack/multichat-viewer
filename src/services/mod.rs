pub mod kick;
pub mod twitch;
pub mod youtube;

use tokio::sync::{mpsc, watch};
use crate::emotes::EmoteStore;
use crate::types::{AppEvent, Platform};

pub fn spawn_service(
    platform: Platform,
    channel: String,
    stream_id: String,
    tx: mpsc::UnboundedSender<AppEvent>,
    ctx: egui::Context,
    emotes: EmoteStore,
) -> watch::Sender<bool> {
    let (cancel_tx, cancel_rx) = watch::channel(false);

    tokio::spawn(async move {
        match platform {
            Platform::Twitch => twitch::run(channel, stream_id, tx, cancel_rx, ctx, emotes).await,
            Platform::Kick => kick::run(channel, stream_id, tx, cancel_rx, ctx, emotes).await,
            Platform::YouTube => youtube::run(channel, stream_id, tx, cancel_rx, ctx, emotes).await,
        }
    });

    cancel_tx
}
