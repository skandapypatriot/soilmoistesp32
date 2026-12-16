use crate::ble::protocol;
use crate::ble::{ConnectionState, DiscoveredDevice};
use crate::engine::{EngineHandle, Toast, UiCommand};
use crate::models::measurement::{Measurement, SensorStatus};
use crate::models::settings::{AppPreferences, DeviceConfig};
use crate::storage::local_store::LocalStore;
use crate::ui::theme::{self, *};
use crate::ui::widgets::{self, TOAST_LIFETIME_SECS};

use eframe::egui::{
    self, vec2, Align, Align2, Color32, Frame, Layout, Margin, Pos2, RichText, ScrollArea, Sense,
    Stroke, Ui,
};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Dashboard,
    Calibrate,
    Settings,
    History,
}

pub struct SoilSenseApp {
    engine: EngineHandle,
    store: LocalStore,
    prefs: AppPreferences,

    // UI state
    tab: Tab,
    selected_device_id: Option<String>,
    quitting: bool,
    form_message: Option<(bool, String)>,
    export_path: String,

    // Cached snapshot from the background engine
    connection: ConnectionState,
    devices: Vec<DiscoveredDevice>,
    measurement: Option<Measurement>,
    config: DeviceConfig,
    firmware_version: String,
    status_message: String,
    last_error: String,
    history_recent: Vec<Measurement>,
    history_len: usize,
    last_update: Option<Instant>,
    connected_since: Option<Instant>,
    toasts: Vec<Toast>,
    seen_config_seq: u64,
    seen_measurement_seq: u64,

    // Animation state
    smooth_moisture: f32,
    last_frame: Instant,

    // Calibration inputs
    dry_input: String,
    wet_input: String,

    // Settings inputs
    cfg_dry_threshold: u8,
    cfg_wet_recovery: u8,
    cfg_wet_threshold: u8,
    cfg_sampling_ms: u32,
    cfg_sleep_ms: u32,
    cfg_lcd_enabled: bool,
    cfg_lcd_address: String,
    cfg_name: String,
}

impl SoilSenseApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_style(&cc.egui_ctx);

        let engine = EngineHandle::start();
        let store = LocalStore::new();
        let prefs = store.load_preferences();
        let export_path = store
            .base_dir()
            .join("soilsense-history.csv")
            .to_string_lossy()
            .to_string();

        let mut app = Self {
            engine,
            store,
            prefs,
            tab: Tab::Dashboard,
            selected_device_id: None,
            quitting: false,
            form_message: None,
            export_path,
            connection: ConnectionState::Disconnected,
            devices: Vec::new(),
            measurement: None,
            config: DeviceConfig::default(),
            firmware_version: "—".to_string(),
            status_message: String::new(),
            last_error: String::new(),
            history_recent: Vec::new(),
            history_len: 0,
            last_update: None,
            connected_since: None,
            toasts: Vec::new(),
            seen_config_seq: 0,
            seen_measurement_seq: 0,
            smooth_moisture: 0.0,
            last_frame: Instant::now(),
            dry_input: "3200".to_string(),
            wet_input: "1400".to_string(),
            cfg_dry_threshold: 30,
            cfg_wet_recovery: 40,
            cfg_wet_threshold: 80,
            cfg_sampling_ms: 5000,
            cfg_sleep_ms: 0,
            cfg_lcd_enabled: true,
            cfg_lcd_address: "0x27".to_string(),
            cfg_name: "SoilSense".to_string(),
        };
        let now = Instant::now();
        app.snapshot(now);
        app.sync_inputs_from_config();
        app
    }

    fn snapshot(&mut self, now: Instant) {
        let s = self.engine.shared.lock().unwrap();
        self.connection = s.connection.clone();
        self.devices = s.devices.clone();
        self.measurement = s.measurement.clone();
        self.config = s.config.clone();
        self.firmware_version = s.firmware_version.clone();
        self.status_message = s.status_message.clone();
        self.last_error = s.last_error.clone();
        self.last_update = s.last_update;
        self.connected_since = s.connected_since;
        self.history_len = s.history.len();
        let start = s.history.len().saturating_sub(100);
        self.history_recent = s.history[start..].to_vec();
        self.toasts = s
            .toasts
            .iter()
            .filter(|t| {
                now.saturating_duration_since(t.created).as_secs_f32() <= TOAST_LIFETIME_SECS
            })
            .cloned()
            .collect();
        let config_seq = s.config_seq;
        let measurement_seq = s.measurement_seq;
        drop(s);

        if config_seq != self.seen_config_seq {
            self.seen_config_seq = config_seq;
            self.sync_inputs_from_config();
        }
        self.seen_measurement_seq = measurement_seq;
    }

    fn sync_inputs_from_config(&mut self) {
        let c = self.config.clone();
        self.dry_input = c.dry.to_string();
        self.wet_input = c.wet.to_string();
        self.cfg_dry_threshold = c.dry_threshold;
        self.cfg_wet_recovery = c.wet_recovery;
        self.cfg_wet_threshold = c.wet_threshold;
        self.cfg_sampling_ms = c.sampling_interval_ms;
        self.cfg_sleep_ms = c.sleep_interval_ms;
        self.cfg_lcd_enabled = c.lcd_enabled;
        self.cfg_lcd_address = format!("0x{:02X}", c.lcd_address);
        self.cfg_name = c.name.clone();
    }

    fn save_prefs(&mut self) {
        if let Err(e) = self.store.save_preferences(&self.prefs) {
            self.form_message = Some((false, format!("Could not save preferences: {e}")));
        }
        self.engine.send(UiCommand::UpdatePrefs(self.prefs.clone()));
    }

    fn connection_visual(&self) -> (&'static str, Color32, bool) {
        match &self.connection {
            ConnectionState::Disconnected => ("Disconnected", SLATE, false),
            ConnectionState::Scanning => ("Scanning...", CYAN, true),
            ConnectionState::Connecting => ("Connecting...", AMBER, true),
            ConnectionState::Connected => ("Connected", TEAL, true),
            ConnectionState::Error(_) => ("BLE Error", RED, false),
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

    fn ui_form_message(&self, ui: &mut Ui) {
        if let Some((ok, msg)) = &self.form_message {
            let col = if *ok { TEAL } else { CORAL };
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
            ui.painter().rect_filled(rect, 10.0, with_alpha(col, 22));
            ui.painter()
                .rect_stroke(rect, 10.0, Stroke::new(1.0_f32, with_alpha(col, 110)));
            ui.painter().text(
                Pos2::new(rect.left() + 12.0, rect.center().y),
                Align2::LEFT_CENTER,
                msg,
                egui::FontId::proportional(12.0),
                col,
            );
        }
    }

    // ---- Header ------------------------------------------------------------

    fn ui_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new("SoilSense")
                        .size(27.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new("USB-powered ESP32 soil moisture monitor")
                        .size(11.5)
                        .color(MUTED),
                );
                let (rect, _) = ui.allocate_exact_size(vec2(190.0, 3.0), Sense::hover());
                paint_pill_gradient(ui.painter(), rect, TEAL, PINK);
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::ghost_button(ui, "Quit", true).clicked() {
                    self.quitting = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if widgets::ghost_button(ui, "Minimize", true).clicked() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                let (label, color, pulsing) = self.connection_visual();
                widgets::status_pill(ui, label, color, pulsing);
            });
        });
    }

    // ---- Left column -------------------------------------------------------

    fn ui_left_column(&mut self, ui: &mut Ui) {
        let scanning = matches!(self.connection, ConnectionState::Scanning);
        let connecting = matches!(self.connection, ConnectionState::Connecting);
        let connected = matches!(self.connection, ConnectionState::Connected);

        theme::card_frame().show(ui, |ui| {
            widgets::section_header(ui, "Connection", "Bluetooth Low Energy · direct");
            ui.add_space(2.0);

            ui.horizontal_wrapped(|ui| {
                if widgets::pill_button(
                    ui,
                    if scanning { "Scanning" } else { "Scan" },
                    CYAN,
                    TEAL,
                    !connected && !connecting && !scanning,
                )
                .clicked()
                {
                    self.selected_device_id = None;
                    self.last_error.clear();
                    self.engine.send(UiCommand::Scan);
                }
                if scanning && widgets::ghost_button(ui, "Stop", true).clicked() {
                    self.engine.send(UiCommand::StopScan);
                }
                if connecting {
                    if widgets::ghost_button(ui, "Cancel", true).clicked() {
                        self.engine.send(UiCommand::Disconnect);
                    }
                } else if connected {
                    if widgets::pill_button(ui, "Disconnect", CORAL, PINK, true).clicked() {
                        self.engine.send(UiCommand::Disconnect);
                    }
                } else if widgets::pill_button(
                    ui,
                    "Connect",
                    TEAL,
                    VIOLET,
                    self.selected_device_id.is_some(),
                )
                .clicked()
                {
                    if let Some(id) = self.selected_device_id.clone() {
                        self.last_error.clear();
                        self.engine.send(UiCommand::Connect(id));
                    }
                }
            });

            ui.horizontal(|ui| {
                if widgets::ghost_button(ui, "Refresh", connected).clicked() {
                    self.engine.send(UiCommand::Refresh);
                }
                if widgets::ghost_button(ui, "Ping", connected).clicked() {
                    self.engine
                        .send(UiCommand::SendCommand(protocol::CMD_PING.to_string()));
                }
            });

            ui.add_space(4.0);
            ui.label(RichText::new("Discovered devices").size(11.5).color(MUTED));

            let list_w = ui.available_width();
            let devices = self.devices.clone();
            ScrollArea::vertical()
                .id_source("devices_scroll")
                .max_height(172.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if devices.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(if scanning {
                                "Listening for SoilSense advertisements..."
                            } else {
                                "No devices yet. Press Scan."
                            })
                            .size(12.0)
                            .color(DIM),
                        );
                        ui.add_space(8.0);
                    } else {
                        for d in &devices {
                            let selected =
                                self.selected_device_id.as_deref() == Some(d.id.as_str());
                            let name = if d.name.trim().is_empty() {
                                "SoilSense"
                            } else {
                                d.name.trim()
                            };
                            if widgets::device_row(ui, list_w, name, &d.id, d.rssi, selected)
                                .clicked()
                            {
                                self.selected_device_id = Some(d.id.clone());
                            }
                            ui.add_space(4.0);
                        }
                    }
                });

            if let Some(status) = self.connection_status_text() {
                ui.add_space(2.0);
                ui.label(RichText::new(status).size(11.5).color(MUTED));
            }
            if !self.last_error.is_empty() {
                ui.label(
                    RichText::new(format!("Error: {}", self.last_error))
                        .size(11.5)
                        .color(CORAL),
                );
            }
        });

        ui.add_space(10.0);
        self.ui_device_card(ui);
    }

    fn connection_status_text(&self) -> Option<String> {
        if !self.status_message.is_empty() {
            return Some(self.status_message.clone());
        }
        None
    }

    fn ui_device_card(&mut self, ui: &mut Ui) {
        let firmware = self.firmware_version.clone();
        let name = self.config.name.clone();
        let selected = self.selected_device_name();
        let last_update = self
            .last_update
            .map(|t| format!("{}s ago", t.elapsed().as_secs()))
            .unwrap_or_else(|| "never".to_string());
        let connected_for = self
            .connected_since
            .map(|t| format!("{}s", t.elapsed().as_secs()))
            .unwrap_or_else(|| "—".to_string());

        theme::card_frame().show(ui, |ui| {
            widgets::section_header(ui, "Device", "");
            ui.add_space(2.0);
            egui::Grid::new("device_grid")
                .num_columns(2)
                .spacing(vec2(12.0, 8.0))
                .show(ui, |ui| {
                    ui.label(RichText::new("Firmware").size(12.0).color(MUTED));
                    ui.label(RichText::new(&firmware).monospace().color(TEXT));
                    ui.end_row();

                    ui.label(RichText::new("Name").size(12.0).color(MUTED));
                    ui.label(RichText::new(&name).color(TEXT));
                    ui.end_row();

                    ui.label(RichText::new("Protocol").size(12.0).color(MUTED));
                    ui.label(
                        RichText::new(format!("v{}", protocol::PROTOCOL_VERSION)).color(TEXT),
                    );
                    ui.end_row();

                    ui.label(RichText::new("Selected").size(12.0).color(MUTED));
                    ui.label(RichText::new(&selected).size(11.5).color(TEXT));
                    ui.end_row();

                    ui.label(RichText::new("Last reading").size(12.0).color(MUTED));
                    ui.label(RichText::new(&last_update).color(TEXT));
                    ui.end_row();

                    ui.label(RichText::new("Connected for").size(12.0).color(MUTED));
                    ui.label(RichText::new(&connected_for).color(TEXT));
                    ui.end_row();
                });

            ui.add_space(6.0);
            ui.label(
                RichText::new(if self.prefs.background_on_close {
                    "Background mode is ON: closing the window minimizes to the taskbar and the monitor keeps running."
                } else {
                    "Background mode is OFF: closing the window exits the app."
                })
                .size(11.0)
                .color(DIM),
            );
        });
    }

    // ---- Right column ------------------------------------------------------

    fn ui_tabs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let tabs = [
                (Tab::Dashboard, "Dashboard"),
                (Tab::Calibrate, "Calibrate"),
                (Tab::Settings, "Settings"),
                (Tab::History, "History"),
            ];
            for (tab, label) in tabs {
                if widgets::tab_button(ui, label, self.tab == tab).clicked() {
                    self.tab = tab;
                }
            }
        });
    }

    fn ui_dashboard(&mut self, ui: &mut Ui) {
        let has_data = self.measurement.is_some();
        let status = self.measurement.as_ref().map(|m| m.status);
        let (c1, c2) = gauge_colors(status);
        let connected = matches!(self.connection, ConnectionState::Connected);

        theme::card_frame().show(ui, |ui| {
            // Stack the gauge above the details on narrower windows so the
            // stat tiles never collide with the gauge.
            let narrow = ui.available_width() < 560.0;
            let gauge_size = if narrow { 184.0 } else { 212.0 };
            let sub = match status {
                Some(s) => s.label(),
                None => "waiting for sensor",
            };

            if narrow {
                ui.vertical(|ui| {
                    widgets::gauge(ui, gauge_size, self.smooth_moisture, has_data, c1, c2, sub);
                    ui.add_space(2.0);
                    self.ui_live_moisture_details(ui, has_data, status, connected, c1, c2);
                });
            } else {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        widgets::gauge(ui, gauge_size, self.smooth_moisture, has_data, c1, c2, sub);
                    });
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 2.0).max(220.0));
                        self.ui_live_moisture_details(ui, has_data, status, connected, c1, c2);
                    });
                });
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);
            self.ui_soil_care_summary(ui, connected);
        });

        ui.add_space(10.0);

        theme::card_frame().show(ui, |ui| {
            widgets::section_header(
                ui,
                "Moisture trend",
                &format!(
                    "Recent readings (last {} shown of {} stored)",
                    self.history_recent.len().min(60),
                    self.history_len
                ),
            );
            ui.add_space(4.0);
            let start = self.history_recent.len().saturating_sub(60);
            let vals: Vec<u8> = self.history_recent[start..]
                .iter()
                .map(|m| m.moisture_percent)
                .collect();
            widgets::sparkline(ui, &vals, 118.0, c1, c2, has_data);
        });
    }

    fn ui_soil_care_summary(&self, ui: &mut Ui, connected: bool) {
        let measurement = self.measurement.as_ref();
        let (badge, color, advice) = match measurement {
            None if connected => (
                "WAITING",
                CYAN,
                "The device is connected; waiting for its next reading.",
            ),
            None => (
                "NEXT STEP",
                SLATE,
                "Connect to SoilSense to get moisture guidance.",
            ),
            Some(m) if m.status == SensorStatus::Disconnected => (
                "SENSOR CHECK",
                CORAL,
                "Check the probe wiring and placement, then wait for a fresh reading.",
            ),
            Some(m) if m.status == SensorStatus::OutOfRange => (
                "SENSOR CHECK",
                CORAL,
                "Check the probe and wiring; recalibrate if readings remain out of range.",
            ),
            Some(m) if m.status == SensorStatus::CalibrationInvalid => (
                "SENSOR CHECK",
                CORAL,
                "Set valid dry and wet calibration points in the Calibration tab.",
            ),
            Some(m) if m.status == SensorStatus::Unknown => (
                "SENSOR CHECK",
                CORAL,
                "Refresh or reconnect the device, then check the probe if this continues.",
            ),
            Some(m) if !m.valid => (
                "SENSOR CHECK",
                CORAL,
                "Check the probe and calibration before acting on this reading.",
            ),
            Some(m) if m.status == SensorStatus::Dry => {
                ("CARE TIP", AMBER, "Check the soil; water if it feels dry.")
            }
            Some(m) if m.status == SensorStatus::Wet => {
                ("CARE TIP", CORAL, "Pause watering and check drainage.")
            }
            Some(_) => (
                "CARE TIP",
                TEAL,
                "No action is suggested by the current thresholds; keep monitoring.",
            ),
        };
        let advice = if !connected && measurement.is_some() {
            format!("Device is disconnected; reconnect for a fresh reading. {advice}")
        } else {
            advice.to_string()
        };

        ui.horizontal_wrapped(|ui| {
            widgets::badge(ui, badge, color);
            ui.label(RichText::new(advice).size(12.0).color(MUTED));
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_live_moisture_details(
        &mut self,
        ui: &mut Ui,
        has_data: bool,
        status: Option<SensorStatus>,
        connected: bool,
        c1: Color32,
        c2: Color32,
    ) {
        widgets::section_header(ui, "Live moisture", "Direct BLE · nothing leaves this PC");

        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            let (label, col) = match status {
                Some(s) => (s.label(), status_color(s)),
                None => ("No data", SLATE),
            };
            let pulsing = connected && has_data && !status.map(|s| s.is_error()).unwrap_or(false);
            widgets::status_pill(ui, label, col, pulsing);
            if let Some(m) = &self.measurement {
                widgets::badge(
                    ui,
                    if m.valid { "VALID" } else { "INVALID" },
                    if m.valid { TEAL } else { RED },
                );
            }
        });

        ui.add_space(4.0);
        // Moisture bar with dry-threshold marker
        let moisture = self
            .measurement
            .as_ref()
            .map(|m| m.moisture_percent)
            .unwrap_or(0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
        let frac = if has_data {
            moisture as f32 / 100.0
        } else {
            0.0
        };
        paint_gradient_progress(ui.painter(), rect, frac, c1, c2);
        let marker_x = rect.left() + rect.width() * (self.config.dry_threshold as f32 / 100.0);
        ui.painter().line_segment(
            [
                Pos2::new(marker_x, rect.top() - 3.0),
                Pos2::new(marker_x, rect.bottom() + 3.0),
            ],
            Stroke::new(2.0_f32, AMBER),
        );
        let wet_marker_x = rect.left() + rect.width() * (self.config.wet_threshold as f32 / 100.0);
        ui.painter().line_segment(
            [
                Pos2::new(wet_marker_x, rect.top() - 3.0),
                Pos2::new(wet_marker_x, rect.bottom() + 3.0),
            ],
            Stroke::new(2.0_f32, CORAL),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("Dry threshold {}%", self.config.dry_threshold))
                    .size(10.5)
                    .color(AMBER),
            );
            ui.label(
                RichText::new(format!("Recovery {}%", self.config.wet_recovery))
                    .size(10.5)
                    .color(TEAL),
            );
            ui.label(
                RichText::new(format!("Too wet {}%", self.config.wet_threshold))
                    .size(10.5)
                    .color(CORAL),
            );
        });

        ui.add_space(4.0);

        // 2 x 2 stat tiles
        let tile_w = ((ui.available_width() - 10.0) / 2.0).max(130.0);
        let raw_val = self
            .measurement
            .as_ref()
            .map(|m| m.raw_adc.to_string())
            .unwrap_or_else(|| "—".to_string());
        let raw_sub = self
            .measurement
            .as_ref()
            .filter(|m| !m.valid)
            .map(|_| "probe check needed")
            .unwrap_or("12-bit ADC");

        let time_val = self
            .measurement
            .as_ref()
            .and_then(|m| m.timestamp.get(11..19))
            .map(|s| s.to_string())
            .unwrap_or_else(|| "—".to_string());
        let (status_val, status_sub) = match &self.measurement {
            Some(m) => (
                m.status.label().to_string(),
                if m.valid {
                    "reading valid".to_string()
                } else {
                    "check probe / calibration".to_string()
                },
            ),
            None => ("No data".to_string(), "connect a device".to_string()),
        };
        let fw_val = self.firmware_version.clone();
        let tile1 = raw_val;
        let tile2 = status_val;
        let tile3 = time_val;
        let tile4 = fw_val;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            widgets::stat_tile(ui, tile_w, "RAW ADC", &tile1, raw_sub, CYAN);
            widgets::stat_tile(
                ui,
                tile_w,
                "SENSOR STATUS",
                &tile2,
                &status_sub,
                status.map(status_color).unwrap_or(SLATE),
            );
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            widgets::stat_tile(
                ui,
                tile_w,
                "LAST UPDATE",
                &tile3,
                "device clock (ms uptime)",
                VIOLET,
            );
            widgets::stat_tile(ui, tile_w, "FIRMWARE", &tile4, "protocol v1", PINK);
        });
    }

    fn ui_calibrate(&mut self, ui: &mut Ui) {
        let connected = matches!(self.connection, ConnectionState::Connected);
        let current_raw = self.measurement.as_ref().map(|m| m.raw_adc);
        let device_dry = self.config.dry;
        let device_wet = self.config.wet;

        theme::card_frame().show(ui, |ui| {
            widgets::section_header(
                ui,
                "Calibration",
                "Empirical mapping from raw ADC to moisture percentage",
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Place the probe in dry air for the dry point, then in water or saturated soil for the wet point. Many capacitive sensors read HIGHER raw when dry — reversed ranges are supported. Moisture % is an empirical calibration, not a laboratory measurement.",
                )
                .size(12.0)
                .color(MUTED),
            );

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Current raw ADC").size(13.0).color(MUTED));
                ui.label(
                    RichText::new(
                        current_raw
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "—".to_string()),
                    )
                    .size(20.0)
                    .strong()
                    .color(CYAN),
                );
                if widgets::ghost_button(ui, "Read now", connected).clicked() {
                    self.engine.send(UiCommand::Refresh);
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Dry raw (0-4095)").size(13.0).color(TEXT));
                ui.add(
                    egui::TextEdit::singleline(&mut self.dry_input)
                        .desired_width(92.0)
                        .hint_text("3200"),
                );
                if widgets::ghost_button(ui, "Use current", connected && current_raw.is_some())
                    .clicked()
                {
                    if let Some(v) = current_raw {
                        self.dry_input = v.to_string();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Wet raw (0-4095)").size(13.0).color(TEXT));
                ui.add(
                    egui::TextEdit::singleline(&mut self.wet_input)
                        .desired_width(92.0)
                        .hint_text("1400"),
                );
                if widgets::ghost_button(ui, "Use current", connected && current_raw.is_some())
                    .clicked()
                {
                    if let Some(v) = current_raw {
                        self.wet_input = v.to_string();
                    }
                }
            });

            ui.add_space(4.0);
            let preview = match self.calibration_inputs() {
                Ok((dry, wet)) => {
                    let mut cfg = self.config.clone();
                    cfg.dry = dry;
                    cfg.wet = wet;
                    match cfg.validate() {
                        Ok(_) => {
                            let msg = if let Some(raw) = current_raw {
                                format!(
                                    "Calibration valid · current raw {} maps to {}%",
                                    raw,
                                    raw_to_percent(raw, dry, wet)
                                )
                            } else {
                                format!(
                                    "Calibration valid · dry {} = 0%, wet {} = 100%",
                                    dry, wet
                                )
                            };
                            Ok((dry, wet, msg))
                        }
                        Err(e) => Err(e),
                    }
                }
                Err(e) => Err(e),
            };

            match &preview {
                Ok((_, _, msg)) => {
                    ui.label(RichText::new(msg).size(12.5).color(TEAL));
                }
                Err(msg) => {
                    ui.label(RichText::new(msg).size(12.5).color(CORAL));
                }
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let can_apply = connected && preview.is_ok();
                if widgets::pill_button(ui, "Apply calibration", TEAL, VIOLET, can_apply).clicked() {
                    if let Ok((dry, wet, _)) = &preview {
                        self.form_message = Some((
                            true,
                            format!("Sending calibration (dry={dry}, wet={wet}) to device..."),
                        ));
                        self.engine.send(UiCommand::WriteCalibration(*dry, *wet));
                    }
                }
                if widgets::pill_button(ui, "Save on device", CYAN, TEAL, connected).clicked() {
                    self.engine
                        .send(UiCommand::SendCommand(protocol::CMD_SAVE_SETTINGS.to_string()));
                    self.form_message = Some((true, "Save to NVS requested.".to_string()));
                }
                if widgets::ghost_button(ui, "Read back from device", connected).clicked() {
                    self.engine.send(UiCommand::Refresh);
                    self.form_message = Some((true, "Reading calibration from device...".to_string()));
                }
            });

            ui.add_space(4.0);
            self.ui_form_message(ui);

            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "Device currently reports dry={}, wet={}. Use 'Use current' with a live reading, or type values manually.",
                    device_dry, device_wet
                ))
                .size(11.0)
                .color(DIM),
            );
        });
    }

    fn calibration_inputs(&self) -> Result<(u16, u16), String> {
        let dry = self
            .dry_input
            .trim()
            .parse::<u16>()
            .map_err(|_| "Dry value must be a number between 0 and 4095.".to_string())?;
        let wet = self
            .wet_input
            .trim()
            .parse::<u16>()
            .map_err(|_| "Wet value must be a number between 0 and 4095.".to_string())?;
        if dry > 4095 || wet > 4095 {
            return Err("Calibration raw values must be between 0 and 4095.".to_string());
        }
        if dry == wet {
            return Err("Dry and wet calibration must differ.".to_string());
        }
        let diff = dry.abs_diff(wet);
        if diff < 100 {
            return Err("Dry/wet separation must be at least 100 ADC counts.".to_string());
        }
        Ok((dry, wet))
    }

    fn ui_settings(&mut self, ui: &mut Ui) {
        let connected = matches!(self.connection, ConnectionState::Connected);

        theme::card_frame().show(ui, |ui| {
            widgets::section_header(
                ui,
                "Thresholds & timing",
                "Written over BLE and persisted in the device's NVS",
            );
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new("Dry threshold").size(12.5).color(MUTED));
                ui.add(
                    egui::Slider::new(&mut self.cfg_dry_threshold, 0..=100).suffix("%"),
                );
            });
            ui.label(
                RichText::new("Raises the 'too dry' alert when moisture is at or below this value.")
                    .size(10.5)
                    .color(DIM),
            );

            ui.horizontal(|ui| {
                ui.label(RichText::new("Wet recovery").size(12.5).color(MUTED));
                ui.add(
                    egui::Slider::new(&mut self.cfg_wet_recovery, 0..=100).suffix("%"),
                );
            });
            ui.label(
                RichText::new("Dry conditions clear once moisture reaches this value; keep it above the dry threshold and below the too-wet threshold.")
                    .size(10.5)
                    .color(DIM),
            );

            ui.horizontal(|ui| {
                ui.label(RichText::new("Too-wet threshold").size(12.5).color(MUTED));
                ui.add(
                    egui::Slider::new(&mut self.cfg_wet_threshold, 0..=100).suffix("%"),
                );
            });
            ui.label(
                RichText::new("Raises a too-wet alert when moisture is at or above this value; keep it above the recovery threshold.")
                    .size(10.5)
                    .color(DIM),
            );

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Sampling interval").size(12.5).color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut self.cfg_sampling_ms)
                        .clamp_range(1000..=3_600_000)
                        .speed(100.0)
                        .suffix(" ms"),
                );
                ui.label(RichText::new("1000 ms – 1 h").size(10.5).color(DIM));
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Sleep interval").size(12.5).color(MUTED));
                ui.add(
                    egui::DragValue::new(&mut self.cfg_sleep_ms)
                        .clamp_range(0..=3_600_000)
                        .speed(100.0)
                        .suffix(" ms"),
                );
                ui.label(RichText::new("0 = off").size(10.5).color(DIM));
            });
            ui.label(
                RichText::new("Sleep > 0 enters deep sleep between cycles only while disconnected. BLE is unavailable during sleep, so keep 0 for live monitoring.")
                    .size(10.5)
                    .color(DIM),
            );

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.cfg_lcd_enabled, "LCD enabled");
                ui.label(RichText::new("I²C address").size(12.5).color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut self.cfg_lcd_address)
                        .desired_width(66.0)
                        .hint_text("0x27"),
                );
                ui.label(RichText::new("Name").size(12.5).color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut self.cfg_name)
                        .desired_width(130.0)
                        .hint_text("SoilSense"),
                );
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let mut build_error = None;
                if widgets::pill_button(ui, "Apply settings", TEAL, VIOLET, connected).clicked() {
                    match self.build_config_from_inputs() {
                        Ok(cfg) => {
                            self.engine.send(UiCommand::WriteConfig(cfg));
                            self.form_message = Some((
                                true,
                                "Settings sent to device; waiting for confirmation.".to_string(),
                            ));
                        }
                        Err(e) => build_error = Some(e),
                    }
                }
                if widgets::pill_button(ui, "Save on device", CYAN, TEAL, connected).clicked() {
                    self.engine
                        .send(UiCommand::SendCommand(protocol::CMD_SAVE_SETTINGS.to_string()));
                    self.form_message = Some((true, "Save to NVS requested.".to_string()));
                }
                if widgets::ghost_button(ui, "Reset device defaults", connected).clicked() {
                    self.engine
                        .send(UiCommand::SendCommand(protocol::CMD_RESET_DEFAULTS.to_string()));
                    self.form_message = Some((
                        true,
                        "Reset-to-defaults requested; device defaults will reload.".to_string(),
                    ));
                }
                if let Some(e) = build_error {
                    self.form_message = Some((false, e));
                }
            });

            ui.add_space(4.0);
            self.ui_form_message(ui);

            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Device reports: dry raw={}, wet raw={}, dryThreshold={}%, wetRecovery={}%, wetThreshold={}%, sampling={} ms, sleep={} ms, LCD {} at 0x{:02X}.",
                    self.config.dry,
                    self.config.wet,
                    self.config.dry_threshold,
                    self.config.wet_recovery,
                    self.config.wet_threshold,
                    self.config.sampling_interval_ms,
                    self.config.sleep_interval_ms,
                    if self.config.lcd_enabled { "on" } else { "off" },
                    self.config.lcd_address,
                ))
                .size(11.0)
                .color(DIM),
            );
        });

        ui.add_space(10.0);

        theme::card_frame().show(ui, |ui| {
            widgets::section_header(
                ui,
                "Notifications & background",
                "Local alerts generated from live BLE data",
            );
            ui.add_space(4.0);
            let mut changed = false;
            changed |= ui
                .checkbox(&mut self.prefs.notifications_enabled, "Enable local notifications")
                .changed();
            ui.add_enabled_ui(self.prefs.notifications_enabled, |ui| {
                ui.horizontal_wrapped(|ui| {
                    changed |= ui.checkbox(&mut self.prefs.notify_dry, "Soil too dry").changed();
                    changed |= ui.checkbox(&mut self.prefs.notify_wet, "Soil too wet").changed();
                    changed |= ui
                        .checkbox(&mut self.prefs.notify_recovered, "Recovered")
                        .changed();
                    changed |= ui
                        .checkbox(&mut self.prefs.notify_sensor_error, "Sensor error")
                        .changed();
                    changed |= ui
                        .checkbox(&mut self.prefs.notify_disconnect, "Disconnect")
                        .changed();
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Cooldown").size(12.5).color(MUTED));
                let mut cd = self.prefs.notification_cooldown_secs.min(86400) as u32;
                if ui
                    .add(
                        egui::DragValue::new(&mut cd)
                            .clamp_range(0..=86400)
                            .suffix(" s"),
                    )
                    .changed()
                {
                    self.prefs.notification_cooldown_secs = cd as u64;
                    changed = true;
                }
            });

            ui.add_space(4.0);
            if ui
                .checkbox(
                    &mut self.prefs.background_on_close,
                    "Keep running in background when window is closed",
                )
                .changed()
            {
                changed = true;
            }
            if changed {
                self.save_prefs();
            }
            ui.label(
                RichText::new(
                    "Closing the window minimizes SoilSense to the taskbar; the background engine keeps reading BLE data and can still raise notifications while minimized. Alerts cannot fire when the app is quit, the device is disconnected, or the ESP32 is in deep sleep.",
                )
                .size(11.0)
                .color(DIM),
            );
        });
    }

    fn build_config_from_inputs(&self) -> Result<DeviceConfig, String> {
        let lcd_addr = parse_lcd_address(&self.cfg_lcd_address)?;
        let mut cfg = self.config.clone();
        cfg.dry_threshold = self.cfg_dry_threshold;
        cfg.wet_recovery = self.cfg_wet_recovery;
        cfg.wet_threshold = self.cfg_wet_threshold;
        cfg.sampling_interval_ms = self.cfg_sampling_ms;
        cfg.sleep_interval_ms = self.cfg_sleep_ms;
        cfg.lcd_enabled = self.cfg_lcd_enabled;
        cfg.lcd_address = lcd_addr;
        cfg.name = self.cfg_name.trim().to_string();
        cfg.validate()?;
        Ok(cfg)
    }

    fn ui_history(&mut self, ui: &mut Ui) {
        let storage = self.store.base_dir().display().to_string();
        theme::card_frame().show(ui, |ui| {
            widgets::section_header(
                ui,
                "Measurement history",
                &format!("{} stored locally · {}", self.history_len, storage),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("CSV export path").size(12.0).color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut self.export_path).desired_width(320.0),
                );
            });
            ui.horizontal_wrapped(|ui| {
                if widgets::pill_button(ui, "Export CSV", TEAL, CYAN, self.history_len > 0)
                    .clicked()
                {
                    let hist = self.engine.shared.lock().unwrap().history.clone();
                    let path = std::path::PathBuf::from(self.export_path.trim());
                    match self.store.export_csv(&hist, &path) {
                        Ok(_) => {
                            self.form_message = Some((
                                true,
                                format!("Exported {} rows to {}", hist.len(), path.display()),
                            ))
                        }
                        Err(e) => self.form_message = Some((false, e)),
                    }
                }
                if widgets::ghost_button(ui, "Clear history", self.history_len > 0).clicked() {
                    self.engine.send(UiCommand::ClearHistory);
                    self.form_message = Some((true, "History cleared.".to_string()));
                }
            });
            ui.add_space(4.0);
            self.ui_form_message(ui);
            ui.add_space(4.0);

            if self.history_recent.is_empty() {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(
                        "No history yet. Connect to a SoilSense device to start collecting measurements.",
                    )
                    .size(12.5)
                    .color(DIM),
                );
                ui.add_space(12.0);
            } else {
                let rows = self.history_recent.clone();
                ScrollArea::vertical()
                    .id_source("history_scroll")
                    .max_height(300.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        egui::Grid::new("history_grid")
                            .num_columns(5)
                            .spacing(vec2(22.0, 7.0))
                            .show(ui, |ui| {
                                for h in ["Time", "Moisture", "Raw ADC", "Status", "Valid"] {
                                    ui.label(
                                        RichText::new(h).size(11.5).strong().color(MUTED),
                                    );
                                }
                                ui.end_row();
                                for m in rows.iter().rev() {
                                    let time =
                                        m.timestamp.get(11..19).unwrap_or(m.timestamp.as_str());
                                    ui.label(
                                        RichText::new(time).monospace().size(12.0).color(TEXT),
                                    );
                                    ui.label(
                                        RichText::new(format!("{}%", m.moisture_percent))
                                            .size(12.5)
                                            .color(status_color(m.status)),
                                    );
                                    ui.label(
                                        RichText::new(m.raw_adc.to_string())
                                            .monospace()
                                            .size(12.0)
                                            .color(TEXT),
                                    );
                                    ui.label(
                                        RichText::new(m.status.label())
                                            .size(12.0)
                                            .color(status_color(m.status)),
                                    );
                                    ui.label(
                                        RichText::new(if m.valid { "yes" } else { "no" })
                                            .size(12.0)
                                            .color(if m.valid { TEAL } else { CORAL }),
                                    );
                                    ui.end_row();
                                }
                            });
                    });
                ui.label(
                    RichText::new(format!(
                        "Showing the most recent {} stored entries. CSV export includes the full local history.",
                        rows.len()
                    ))
                    .size(10.5)
                    .color(DIM),
                );
            }
        });
    }
}

impl eframe::App for SoilSenseApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_frame)
            .as_secs_f32()
            .min(0.25);
        self.last_frame = now;

        self.snapshot(now);

        // Close-to-background: cancel close and minimize to the taskbar instead.
        if ctx.input(|i| i.viewport().close_requested())
            && self.prefs.background_on_close
            && !self.quitting
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        // Smooth gauge animation.
        let target = self
            .measurement
            .as_ref()
            .map(|m| m.moisture_percent as f32)
            .unwrap_or(0.0);
        let k = 1.0 - (-dt * 7.0).exp();
        self.smooth_moisture += (target - self.smooth_moisture) * k;
        if (target - self.smooth_moisture).abs() < 0.05 {
            self.smooth_moisture = target;
        }

        let time = ctx.input(|i| i.time);
        theme::paint_background(ctx, time);

        egui::TopBottomPanel::top("header")
            .frame(
                Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin {
                        left: 22.0,
                        right: 22.0,
                        top: 14.0,
                        bottom: 10.0,
                    }),
            )
            .show(ctx, |ui| self.ui_header(ui));

        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin {
                        left: 22.0,
                        right: 22.0,
                        top: 4.0,
                        bottom: 16.0,
                    }),
            )
            .show(ctx, |ui| {
                let avail = ui.available_size();
                let left_w = 300.0f32.min((avail.x * 0.36).max(260.0));
                ui.horizontal_top(|ui| {
                    let left_h = avail.y;
                    ui.allocate_ui_with_layout(
                        vec2(left_w, left_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ScrollArea::vertical()
                                .id_source("left_scroll")
                                .max_height(left_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(left_w - 12.0);
                                    self.ui_left_column(ui);
                                });
                        },
                    );
                    ui.add_space(8.0);
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), left_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(ui.available_width());
                            self.ui_tabs(ui);
                            ui.add_space(8.0);
                            let content_h = ui.available_height().max(120.0);
                            ScrollArea::vertical()
                                .id_source("right_scroll")
                                .max_height(content_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    match self.tab {
                                        Tab::Dashboard => self.ui_dashboard(ui),
                                        Tab::Calibrate => self.ui_calibrate(ui),
                                        Tab::Settings => self.ui_settings(ui),
                                        Tab::History => self.ui_history(ui),
                                    }
                                });
                        },
                    );
                });
            });

        // Animated in-app toast overlay (bottom-right).
        if !self.toasts.is_empty() {
            let toasts = self.toasts.clone();
            egui::Area::new(egui::Id::new("toast_overlay"))
                .anchor(Align2::RIGHT_BOTTOM, vec2(-22.0, -22.0))
                .order(egui::Order::Foreground)
                .interactable(false)
                .show(ctx, |ui| {
                    widgets::toast_stack(ui, &toasts, now);
                });
        }

        // Keep background animations and toast fade-ins smooth (~30 fps).
        ctx.request_repaint_after(Duration::from_millis(33));
    }
}

// ---- Helpers ---------------------------------------------------------------

fn status_color(status: SensorStatus) -> Color32 {
    match status {
        SensorStatus::Ok => TEAL,
        SensorStatus::Dry => AMBER,
        SensorStatus::Wet => CORAL,
        SensorStatus::Disconnected
        | SensorStatus::OutOfRange
        | SensorStatus::CalibrationInvalid
        | SensorStatus::Unknown => CORAL,
    }
}

fn gauge_colors(status: Option<SensorStatus>) -> (Color32, Color32) {
    match status {
        Some(SensorStatus::Ok) => (TEAL, CYAN),
        Some(SensorStatus::Dry) => (AMBER, CORAL),
        Some(SensorStatus::Wet) => (CORAL, PINK),
        Some(SensorStatus::Disconnected)
        | Some(SensorStatus::OutOfRange)
        | Some(SensorStatus::CalibrationInvalid) => (CORAL, PINK),
        _ => (SLATE, VIOLET),
    }
}

fn raw_to_percent(raw: u16, dry: u16, wet: u16) -> u8 {
    if dry == wet {
        return 0;
    }
    let percent: i32 = if dry > wet {
        (dry as i32 - raw as i32) * 100 / (dry as i32 - wet as i32)
    } else {
        (raw as i32 - dry as i32) * 100 / (wet as i32 - dry as i32)
    };
    percent.clamp(0, 100) as u8
}

fn parse_lcd_address(s: &str) -> Result<u8, String> {
    let t = s.trim();
    let hex = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    let v = u8::from_str_radix(hex, 16)
        .map_err(|_| "LCD address must be hex like 0x27.".to_string())?;
    if !(0x03..=0x77).contains(&v) {
        return Err("LCD address must be between 0x03 and 0x77.".to_string());
    }
    Ok(v)
}
