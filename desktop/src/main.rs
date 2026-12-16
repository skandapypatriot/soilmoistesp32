#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code, unused_imports, unused_variables)]

mod app;
mod ble;
mod engine;
mod models;
mod services;
mod storage;
mod ui;

use app::SoilSenseApp;

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SoilSense")
            .with_inner_size([980.0, 760.0])
            .with_min_inner_size([820.0, 620.0]),
        ..Default::default()
    };

    eframe::run_native(
        "SoilSense",
        options,
        Box::new(|cc| Box::new(SoilSenseApp::new(cc))),
    )
}
