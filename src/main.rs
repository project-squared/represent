mod api;
mod app;
mod color;
mod deck;
mod markdown;
mod pptx;
mod vim;

use app::RepresentApp;
use eframe::egui;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

fn main() -> eframe::Result<()> {
    let env_port = std::env::var("REPRESENT_PORT").ok();
    let cli = api::parse_cli_args(std::env::args(), env_port.as_deref());
    let api_online = Arc::new(AtomicBool::new(false));
    let shared = Arc::new(Mutex::new(api::SharedState::default()));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("Represent"),
        ..Default::default()
    };

    eframe::run_native(
        "Represent",
        options,
        Box::new(move |cc| {
            api::start_server(
                cli.port,
                cc.egui_ctx.clone(),
                Arc::clone(&api_online),
                Arc::clone(&shared),
            );
            Ok(Box::new(RepresentApp::with_api(
                cli.initial_file,
                cli.port,
                api_online,
                shared,
            )))
        }),
    )
}
