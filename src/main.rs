#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bbcode;
mod fchat;
mod storage;
mod video_bg;

use app::SkubChatApp;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Skub-Chat")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([800.0, 550.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Skub-Chat",
        options,
        Box::new(|cc| Ok(Box::new(SkubChatApp::new(cc)))),
    )
}
