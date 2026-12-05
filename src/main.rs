mod app;
mod color;
mod deck;
mod markdown;
mod vim;

use app::RepresentApp;
use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let initial_file = std::env::args().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("Represent"),
        ..Default::default()
    };

    eframe::run_native(
        "Represent",
        options,
        Box::new(|_cc| Ok(Box::new(RepresentApp::new(initial_file)))),
    )
}
