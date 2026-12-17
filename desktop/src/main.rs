#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code, unused_imports, unused_variables)]

mod app;
mod ble;
mod engine;
mod notifications;
mod storage;
mod telemetry;
mod ui;

use app::SoilSenseApp;

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SoilSense — ESP32 Soil Moisture BLE Monitor")
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([980.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "SoilSense",
        options,
        Box::new(|cc| Box::new(SoilSenseApp::new(cc))),
    )
}
