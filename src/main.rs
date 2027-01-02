#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod emotes;
mod export;
mod i18n;
#[path = "../obs-overlay/server.rs"]
mod obs_overlay;
mod services;
mod sound_worker;
mod theme;
mod tts_worker;
mod types;
mod utils;
mod window_opacity;

use app::{LaunchOptions, MultiChatApp};
use eframe::egui;
use types::{Language, UiTheme};

fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn parse_launch_options() -> LaunchOptions {
    let args: Vec<String> = std::env::args().collect();
    let demo_mode = args.iter().any(|a| a == "--demo");
    let start_stats = args.iter().any(|a| a == "--stats");
    let language_override = args.windows(2).find_map(|w| {
        if w[0] == "--lang" {
            match w[1].to_ascii_lowercase().as_str() {
                "en" => Some(Language::En),
                "es" => Some(Language::Es),
                _ => None,
            }
        } else {
            None
        }
    });
    let theme_override = args.windows(2).find_map(|w| {
        if w[0] == "--theme" {
            UiTheme::from_cli_str(&w[1])
        } else {
            None
        }
    });
    LaunchOptions {
        demo_mode,
        start_stats,
        language_override,
        theme_override,
    }
}

fn main() -> eframe::Result<()> {
    let launch = parse_launch_options();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to create Tokio runtime");
    let _guard = rt.enter();

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1120.0, 740.0])
        .with_min_inner_size([640.0, 420.0])
        .with_title("MultiChat");

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "MultiChat",
        options,
        Box::new(move |cc| Ok(Box::new(MultiChatApp::new(cc, launch)))),
    )
}
