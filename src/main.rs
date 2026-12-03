mod config;
mod engine;
mod gui;
mod input;
mod kwin;
mod pattern;
mod random;
mod window;

use std::sync::Arc;

fn main() -> eframe::Result<()> {
    let config = config::load_current();
    let shared = Arc::new(engine::Shared::new(config.clone()));
    shared.mode_changed(config.mode);
    engine::start(shared.clone());
    let watcher = shared.clone();
    std::thread::Builder::new().name("window".into()).spawn(move || window::run(watcher)).ok();
    let bridge = shared.clone();
    std::thread::Builder::new().name("kwin".into()).spawn(move || kwin::run(bridge)).ok();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("mySelf Clicker")
            .with_app_id("myselfclicker")
            .with_inner_size([540.0, 520.0])
            .with_min_inner_size([500.0, 420.0]),
        ..Default::default()
    };
    let result = eframe::run_native("mySelf Clicker", options, Box::new(move |cc| Ok(Box::new(gui::App::new(cc, shared)))));
    kwin::unload();
    result
}
