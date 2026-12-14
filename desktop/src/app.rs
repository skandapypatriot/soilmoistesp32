#![allow(dead_code)]
use crate::ble::{BleBackend, BleEvent, ConnectionState, DiscoveredDevice};
use crate::models::measurement::{Measurement, SensorStatus};
use crate::models::settings::{AppPreferences, DeviceConfig};
use crate::services::notifications::{show_local_notification, NotificationManager};
use crate::storage::local_store::LocalStore;

use eframe::egui;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

pub struct SoilSenseApp {
    backend: BleBackend,
    rx: Receiver<BleEvent>,
    store: LocalStore,

    // Connection
    connection: ConnectionState,
    devices: Vec<DiscoveredDevice>,
    selected_device_id: Option<String>,
    last_info: String,
    last_error: String,

    // Live data
    measurement: Option<Measurement>,
    firmware_version: String,
    config: DeviceConfig,

    // History
    history: Vec<Measurement>,
    prefs: AppPreferences,

    // UI state
    status_message: String,
    last_refresh: Option<Instant>,
    export_path: String,
    notifications: NotificationManager,

    // calibration inputs
    dry_input: String,
    wet_input: String,
    dry_threshold_input: String,
    wet_recovery_input: String,
    sampling_interval_input: String,
    sleep_interval_input: String,
}

impl SoilSenseApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (backend, rx) = BleBackend::new();
        let store = LocalStore::new();
        let prefs = store.load_preferences();
        let history = store.load_history();
        let config = DeviceConfig::default();

        let mut notifications = NotificationManager::default();
        notifications.enabled = prefs.notifications_enabled;
        notifications.notify_dry = prefs.notify_dry;
        notifications.notify_recovered = prefs.notify_recovered;
        notifications.notify_sensor_error = prefs.notify_sensor_error;
        notifications.notify_disconnect = prefs.notify_disconnect;
        notifications.set_cooldown_secs(prefs.notification_cooldown_secs);

        let export_path = store
            .base_dir()
            .join("soilsense-history.csv")
            .to_string_lossy()
            .to_string();

        Self {
            backend,
            rx,
            store,
            connection: ConnectionState::Disconnected,
            devices: Vec::new(),
            selected_device_id: None,
            last_info: String::new(),
            last_error: String::new(),
            measurement: None,
            firmware_version: String::from("-"),
            dry_input: config.dry.to_string(),
            wet_input: config.wet.to_string(),
            dry_threshold_input: config.dry_threshold.to_string(),
            wet_recovery_input: config.wet_recovery.to_string(),
            sampling_interval_input: config.sampling_interval_ms.to_string(),
            sleep_interval_input: config.sleep_interval_ms.to_string(),
            config,
            history,
            prefs,
            status_message: "Ready. Scan for a SoilSense device.".to_string(),
            last_refresh: None,
            export_path,
            notifications,
        }
    }

    fn poll_events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                BleEvent::State(s) => {
                    let was_connected = matches!(self.connection, ConnectionState::Connected);
                    if was_connected
                        && matches!(s, ConnectionState::Disconnected | ConnectionState::Error(_))
                    {
                        if let Some((_, msg)) = self.notifications.evaluate_disconnect() {
                            let _ = show_local_notification("SoilSense", &msg);
                            self.status_message = msg.clone();
                        }
                    }
                    self.connection = s;
                }
                BleEvent::Devices(list) => {
                    self.devices = list;
                }
                BleEvent::Measurement(m) => {
                    self.handle_measurement(m);
                }
                BleEvent::Config(cfg) => {
                    self.config = cfg.clone();
                    self.dry_input = cfg.dry.to_string();
                    self.wet_input = cfg.wet.to_string();
                    self.dry_threshold_input = cfg.dry_threshold.to_string();
                    self.wet_recovery_input = cfg.wet_recovery.to_string();
                    self.sampling_interval_input = cfg.sampling_interval_ms.to_string();
                    self.sleep_interval_input = cfg.sleep_interval_ms.to_string();
                    self.last_info = "Configuration loaded from device.".to_string();
                }
                BleEvent::FirmwareVersion(v) => {
                    self.firmware_version = v;
                }
                BleEvent::Info(msg) => {
                    // Handle RAW: messages used as partial updates from stub/notifications.
                    if let Some(raw_str) = msg.strip_prefix("RAW:") {
                        if let Ok(raw) = raw_str.trim().parse::<u16>() {
                            if let Some(m) = &mut self.measurement {
                                m.raw_adc = raw;
                            }
                        }
                    } else {
                        self.status_message = msg.clone();
                        self.last_info = msg;
                    }
                }
                BleEvent::Error(msg) => {
                    self.status_message = format!("Error: {msg}");
                    self.last_error = msg;
                }
            }
        }
    }

    fn handle_measurement(&mut self, m: Measurement) {
        // Merge partial updates (some notifications may carry only moisture/raw).
        let merged = if let Some(prev) = &self.measurement {
            let moisture = m.moisture_percent;
            let raw = if m.raw_adc == 0 && prev.raw_adc != 0 {
                prev.raw_adc
            } else {
                m.raw_adc
            };
            let status =
                if m.status == SensorStatus::Unknown && prev.status != SensorStatus::Unknown {
                    prev.status
                } else {
                    m.status
                };
            let valid = if m.status == SensorStatus::Unknown {
                prev.valid
            } else {
                m.valid
            };
            Measurement {
                timestamp: m.timestamp,
                moisture_percent: moisture,
                raw_adc: raw,
                status,
                valid,
            }
        } else {
            m
        };

        // Notification evaluation
        if let Some((_, msg)) = self.notifications.evaluate_measurement(merged.status) {
            let _ = show_local_notification("SoilSense", &msg);
            self.last_info = msg;
        }

        self.measurement = Some(merged.clone());
        let max = self.prefs.max_history_points.max(10);
        if let Err(e) = self
            .store
            .append_measurement(&mut self.history, merged, max)
        {
            self.last_error = format!("History save failed: {e}");
        }
        self.last_refresh = Some(Instant::now());
    }

    fn connection_label(&self) -> (&'static str, egui::Color32) {
        match &self.connection {
            ConnectionState::Disconnected => ("Disconnected", egui::Color32::GRAY),
            ConnectionState::Scanning => ("Scanning...", egui::Color32::YELLOW),
            ConnectionState::Connecting => ("Connecting...", egui::Color32::LIGHT_YELLOW),
            ConnectionState::Connected => ("Connected", egui::Color32::GREEN),
            ConnectionState::Error(_) => ("Error", egui::Color32::RED),
        }
    }

    fn status_color(status: SensorStatus) -> egui::Color32 {
        match status {
            SensorStatus::Ok | SensorStatus::Wet => egui::Color32::from_rgb(60, 160, 90),
            SensorStatus::Dry => egui::Color32::from_rgb(220, 160, 40),
            SensorStatus::Disconnected
            | SensorStatus::OutOfRange
            | SensorStatus::CalibrationInvalid
            | SensorStatus::Unknown => egui::Color32::from_rgb(210, 70, 70),
        }
    }

    fn selected_device_name(&self) -> String {
        if let Some(id) = &self.selected_device_id {
            if let Some(d) = self.devices.iter().find(|d| &d.id == id) {
                return format!("{} ({})", d.name, d.id);
            }
            return id.clone();
        }
        "None".to_string()
    }

    fn ui_header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("SoilSense");
            ui.label("USB-powered ESP32 soil moisture monitor");
        });
        ui.horizontal_wrapped(|ui| {
            let (label, color) = self.connection_label();
            ui.colored_label(color, format!("● {label}"));
            ui.separator();
            ui.label(format!("Device: {}", self.selected_device_name()));
            ui.separator();
            ui.label(format!("Firmware: {}", self.firmware_version));
            if let Some(t) = self.last_refresh {
                let secs = t.elapsed().as_secs();
                ui.separator();
                ui.label(format!("Last update: {secs}s ago"));
            }
        });
        if !self.last_error.is_empty() {
            ui.colored_label(
                egui::Color32::RED,
                format!("Last error: {}", self.last_error),
            );
        }
        if !self.status_message.is_empty() {
            ui.label(&self.status_message);
        }
        ui.separator();
    }

    fn ui_connection(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.heading("BLE Connection");
            ui.horizontal_wrapped(|ui| {
                let scanning = matches!(self.connection, ConnectionState::Scanning);
                if ui
                    .add_enabled(!scanning, egui::Button::new("Scan"))
                    .clicked()
                {
                    self.last_error.clear();
                    self.backend.start_scan();
                    self.status_message = "Scanning for SoilSense devices...".to_string();
                }
                if ui
                    .add_enabled(scanning, egui::Button::new("Stop scan"))
                    .clicked()
                {
                    self.backend.stop_scan();
                }
                let can_connect = self.selected_device_id.is_some()
                    && !matches!(
                        self.connection,
                        ConnectionState::Connected | ConnectionState::Connecting
                    );
                if ui
                    .add_enabled(can_connect, egui::Button::new("Connect"))
                    .clicked()
                {
                    if let Some(id) = self.selected_device_id.clone() {
                        self.last_error.clear();
                        self.backend.connect(id);
                    }
                }
                let can_disconnect = matches!(self.connection, ConnectionState::Connected);
                if ui
                    .add_enabled(can_disconnect, egui::Button::new("Disconnect"))
                    .clicked()
                {
                    self.backend.disconnect();
                }
                if ui
                    .add_enabled(can_disconnect, egui::Button::new("Refresh"))
                    .clicked()
                {
                    self.backend.refresh();
                }
            });

            ui.label("Discovered devices:");
            egui::ScrollArea::vertical()
                .max_height(120.0)
                .show(ui, |ui| {
                    if self.devices.is_empty() {
                        ui.label("No devices found yet. Click Scan.");
                    } else {
                        for d in self.devices.clone() {
                            let selected = self.selected_device_id.as_ref() == Some(&d.id);
                            let rssi = d
                                .rssi
                                .map(|r| format!("{r} dBm"))
                                .unwrap_or_else(|| "RSSI n/a".to_string());
                            let label = format!("{}  [{}]  {}", d.name, d.id, rssi);
                            if ui.selectable_label(selected, label).clicked() {
                                self.selected_device_id = Some(d.id.clone());
                            }
                        }
                    }
                });
            ui.small("Windows Bluetooth must be enabled. The device advertises as 'SoilSense'.");
        });
    }

    fn ui_dashboard(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.heading("Live measurement");
            if let Some(m) = &self.measurement.clone() {
                let color = Self::status_color(m.status);
                ui.horizontal(|ui| {
                    ui.label("Moisture:");
                    ui.colored_label(
                        color,
                        egui::RichText::new(format!("{}%", m.moisture_percent))
                            .size(28.0)
                            .strong(),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Raw ADC:");
                    ui.monospace(format!("{}", m.raw_adc));
                    ui.separator();
                    ui.label("Status:");
                    ui.colored_label(color, m.status.label());
                    ui.separator();
                    ui.label(if m.valid { "Valid" } else { "Invalid" });
                });
                ui.horizontal(|ui| {
                    ui.label("Timestamp:");
                    ui.monospace(&m.timestamp);
                });

                // Simple bar
                let bar = egui::ProgressBar::new(m.moisture_percent as f32 / 100.0)
                    .text(format!("{}%", m.moisture_percent))
                    .fill(color);
                ui.add(bar);
            } else {
                ui.label("No measurement received yet.");
                ui.label("Connect to a SoilSense device to see live data.");
            }

            if let Some(err) = &self.connection_error() {
                ui.colored_label(egui::Color32::RED, err);
            }
        });
    }

    fn connection_error(&self) -> Option<String> {
        if let ConnectionState::Error(e) = &self.connection {
            Some(e.clone())
        } else {
            None
        }
    }

    fn ui_calibration(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.heading("Calibration");
            ui.label("Calibration maps raw ADC readings to moisture %. It is empirical, not a laboratory measurement.");
            let connected = matches!(self.connection, ConnectionState::Connected);

            ui.horizontal(|ui| {
                ui.label("Dry raw (0-4095):");
                ui.add(egui::TextEdit::singleline(&mut self.dry_input).desired_width(100.0));
                if ui.add_enabled(connected, egui::Button::new("Use current raw as dry")).clicked() {
                    if let Some(m) = &self.measurement {
                        self.dry_input = m.raw_adc.to_string();
                    }
                    self.backend.send_command(crate::ble::protocol::CMD_SET_DRY_HERE.to_string());
                }
            });
            ui.horizontal(|ui| {
                ui.label("Wet raw (0-4095):");
                ui.add(egui::TextEdit::singleline(&mut self.wet_input).desired_width(100.0));
                if ui.add_enabled(connected, egui::Button::new("Use current raw as wet")).clicked() {
                    if let Some(m) = &self.measurement {
                        self.wet_input = m.raw_adc.to_string();
                    }
                    self.backend.send_command(crate::ble::protocol::CMD_SET_WET_HERE.to_string());
                }
            });

            ui.horizontal(|ui| {
                if ui.add_enabled(connected, egui::Button::new("Apply calibration to device")).clicked() {
                    match (self.dry_input.trim().parse::<u16>(), self.wet_input.trim().parse::<u16>()) {
                        (Ok(dry), Ok(wet)) => {
                            let mut cfg = self.config.clone();
                            cfg.dry = dry;
                            cfg.wet = wet;
                            match cfg.validate() {
                                Ok(_) => {
                                    self.backend.write_calibration(dry, wet);
                                    self.config.dry = dry;
                                    self.config.wet = wet;
                                    self.status_message = "Calibration sent.".to_string();
                                }
                                Err(e) => self.last_error = e,
                            }
                        }
                        _ => self.last_error = "Calibration values must be numbers (0-4095).".to_string(),
                    }
                }
                if ui.add_enabled(connected, egui::Button::new("Read back from device")).clicked() {
                    self.backend.refresh();
                }
            });
            ui.small("Tip: place probe in dry air for dry point, then in water/wet soil for wet point. Values depend on your sensor.");
        });
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.heading("Device settings");
            let connected = matches!(self.connection, ConnectionState::Connected);

            ui.horizontal(|ui| {
                ui.label("Dry threshold (%):");
                ui.add(egui::TextEdit::singleline(&mut self.dry_threshold_input).desired_width(80.0));
                ui.label("Wet recovery (%):");
                ui.add(egui::TextEdit::singleline(&mut self.wet_recovery_input).desired_width(80.0));
            });
            ui.horizontal(|ui| {
                ui.label("Sampling interval (ms):");
                ui.add(egui::TextEdit::singleline(&mut self.sampling_interval_input).desired_width(100.0));
                ui.label("Sleep interval (ms, 0=off):");
                ui.add(egui::TextEdit::singleline(&mut self.sleep_interval_input).desired_width(100.0));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.config.lcd_enabled, "LCD enabled");
                ui.label(format!("LCD address: 0x{:02X}", self.config.lcd_address));
            });

            ui.horizontal(|ui| {
                if ui.add_enabled(connected, egui::Button::new("Apply settings to device")).clicked() {
                    self.apply_settings();
                }
                if ui.add_enabled(connected, egui::Button::new("Save on device (NVS)")).clicked() {
                    self.backend.send_command(crate::ble::protocol::CMD_SAVE_SETTINGS.to_string());
                }
                if ui.add_enabled(connected, egui::Button::new("Reset device defaults")).clicked() {
                    self.backend.send_command(crate::ble::protocol::CMD_RESET_DEFAULTS.to_string());
                }
            });
            ui.small("Sleep interval: when > 0 and disconnected, the device enters deep sleep between cycles. BLE is unavailable while sleeping.");
        });
    }

    fn apply_settings(&mut self) {
        let dry_t = self.dry_threshold_input.trim().parse::<u8>();
        let wet_t = self.wet_recovery_input.trim().parse::<u8>();
        let samp = self.sampling_interval_input.trim().parse::<u32>();
        let sleep = self.sleep_interval_input.trim().parse::<u32>();
        match (dry_t, wet_t, samp, sleep) {
            (
                Ok(dry_threshold),
                Ok(wet_recovery),
                Ok(sampling_interval_ms),
                Ok(sleep_interval_ms),
            ) => {
                let mut cfg = self.config.clone();
                cfg.dry_threshold = dry_threshold;
                cfg.wet_recovery = wet_recovery;
                cfg.sampling_interval_ms = sampling_interval_ms;
                cfg.sleep_interval_ms = sleep_interval_ms;
                match cfg.validate() {
                    Ok(_) => {
                        self.config = cfg.clone();
                        self.backend.write_config(cfg);
                        self.status_message = "Settings sent to device.".to_string();
                    }
                    Err(e) => self.last_error = e,
                }
            }
            _ => self.last_error = "Settings values are invalid numbers.".to_string(),
        }
    }

    fn ui_notifications(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.heading("Local notifications");
            ui.label("Notifications are generated locally from received BLE data. They do not work when the app is closed or the device is disconnected/asleep.");

            let mut changed = false;
            changed |= ui.checkbox(&mut self.prefs.notifications_enabled, "Enable notifications").changed();
            ui.horizontal_wrapped(|ui| {
                changed |= ui.checkbox(&mut self.prefs.notify_dry, "Dry soil").changed();
                changed |= ui.checkbox(&mut self.prefs.notify_recovered, "Recovered").changed();
                changed |= ui.checkbox(&mut self.prefs.notify_sensor_error, "Sensor error").changed();
                changed |= ui.checkbox(&mut self.prefs.notify_disconnect, "Disconnect").changed();
            });
            ui.horizontal(|ui| {
                ui.label("Cooldown (seconds):");
                let mut cooldown = self.prefs.notification_cooldown_secs as i64;
                if ui.add(egui::DragValue::new(&mut cooldown).clamp_range(0..=86400)).changed() {
                    self.prefs.notification_cooldown_secs = cooldown.max(0) as u64;
                    changed = true;
                }
            });

            if changed {
                self.notifications.enabled = self.prefs.notifications_enabled;
                self.notifications.notify_dry = self.prefs.notify_dry;
                self.notifications.notify_recovered = self.prefs.notify_recovered;
                self.notifications.notify_sensor_error = self.prefs.notify_sensor_error;
                self.notifications.notify_disconnect = self.prefs.notify_disconnect;
                self.notifications.set_cooldown_secs(self.prefs.notification_cooldown_secs);
                if let Err(e) = self.store.save_preferences(&self.prefs) {
                    self.last_error = format!("Failed to save preferences: {e}");
                }
            }
        });
    }

    fn ui_history(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.heading("Measurement history");
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Points: {}", self.history.len()));
                ui.label(format!("Storage: {}", self.store.base_dir().display()));
                if ui.button("Export CSV").clicked() {
                    let path = std::path::PathBuf::from(self.export_path.trim());
                    match self.store.export_csv(&self.history, &path) {
                        Ok(_) => {
                            self.status_message = format!("CSV exported to {}", path.display())
                        }
                        Err(e) => self.last_error = e,
                    }
                }
                if ui.button("Clear history").clicked() {
                    self.history.clear();
                    if let Err(e) = self.store.save_history(&self.history) {
                        self.last_error = format!("Failed to clear history: {e}");
                    } else {
                        self.status_message = "History cleared.".to_string();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("CSV path:");
                ui.add(egui::TextEdit::singleline(&mut self.export_path).desired_width(350.0));
            });

            egui::ScrollArea::vertical()
                .max_height(180.0)
                .show(ui, |ui| {
                    egui::Grid::new("history_grid")
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("Time");
                            ui.strong("Moisture");
                            ui.strong("Raw");
                            ui.strong("Status");
                            ui.strong("Valid");
                            ui.end_row();
                            for m in self.history.iter().rev().take(100) {
                                ui.monospace(&m.timestamp);
                                ui.label(format!("{}%", m.moisture_percent));
                                ui.label(m.raw_adc.to_string());
                                ui.label(m.status.label());
                                ui.label(if m.valid { "yes" } else { "no" });
                                ui.end_row();
                            }
                        });
                });
            ui.small("Showing the most recent 100 entries. CSV export includes full history.");
        });
    }
}

impl eframe::App for SoilSenseApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();
        // Repaint periodically so live data updates show up.
        ctx.request_repaint_after(Duration::from_millis(500));

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(6.0);
            self.ui_header(ui);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.ui_connection(ui);
                ui.add_space(6.0);
                self.ui_dashboard(ui);
                ui.add_space(6.0);
                self.ui_calibration(ui);
                ui.add_space(6.0);
                self.ui_settings(ui);
                ui.add_space(6.0);
                self.ui_notifications(ui);
                ui.add_space(6.0);
                self.ui_history(ui);
                ui.add_space(8.0);
                ui.small("SoilSense is USB-powered. BLE is unavailable while the ESP32 is in deep sleep. Data shown is only from real device communication.");
            });
        });
    }
}
