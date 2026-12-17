//! Main window: header bar, node sidebar, and the telemetry workspace
//! (gauge, thresholds, trend chart, stat strip, device configuration).

use crate::ble::{protocol, ConnectionState};
use crate::engine::{EngineHandle, Toast, UiCommand};
use crate::storage::config::{AppPreferences, DeviceConfig, NodeConfig};
use crate::storage::local_store::LocalStore;
use crate::telemetry::history::TrendRange;
use crate::telemetry::reading::Reading;
use crate::ui::theme::{self, *};
use crate::ui::widgets::{self, NodeCardData, TOAST_LIFETIME_SECS};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, vec2, Align, Align2, Color32, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, Ui,
};

pub struct SoilSenseApp {
    engine: EngineHandle,
    store: LocalStore,
    prefs: AppPreferences,

    // UI state
    selected_node: Option<String>,
    node_configs: Vec<NodeConfig>,
    trend_range: TrendRange,
    quitting: bool,
    form_message: Option<(bool, String)>,
    show_config: bool,
    show_prefs: bool,

    // Cached snapshot from the engine
    connection: ConnectionState,
    nodes: Vec<crate::engine::NodeInfo>,
    active_node: Option<String>,
    device_config: Option<DeviceConfig>,
    firmware_version: Option<String>,
    reading: Option<Reading>,
    latest_by_node: std::collections::HashMap<String, Reading>,
    history: Vec<Reading>,
    history_len: usize,
    daily_average: Option<f32>,
    status_message: String,
    last_error: String,
    last_update: Option<Instant>,
    connected_since: Option<Instant>,
    scanning: bool,
    toasts: Vec<Toast>,
    data_dir: String,
    seen_config_seq: u64,
    seen_reading_seq: u64,

    // Animation state
    smooth_moisture: f32,
    last_frame: Instant,

    // Form inputs
    threshold_input: u8,
    cooldown_minutes: u32,
    alert_enabled: bool,
    node_name_input: String,
    dry_input: String,
    wet_input: String,
    cfg_sampling_ms: u32,
    cfg_sleep_ms: u32,
    cfg_lcd_enabled: bool,
    cfg_lcd_address: String,
    cfg_wet_recovery: u8,
    last_sent_threshold: u8,

    // Preferences form
    pref_notif_enabled: bool,
    pref_notify_dry: bool,
    pref_notify_recovered: bool,
    pref_notify_error: bool,
    pref_notify_disconnect: bool,
    pref_cooldown_secs: u32,
    pref_max_history: u32,
    pref_background_on_close: bool,
    pref_default_threshold: u8,
    pref_default_cooldown: u32,
}

impl SoilSenseApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_style(&cc.egui_ctx);

        let engine = EngineHandle::start();
        let store = LocalStore::new();
        let prefs = store.load_config().prefs;

        let mut app = Self {
            engine,
            store,
            prefs,
            selected_node: None,
            node_configs: Vec::new(),
            trend_range: TrendRange::OneDay,
            quitting: false,
            form_message: None,
            show_config: false,
            show_prefs: false,
            connection: ConnectionState::Disconnected,
            nodes: Vec::new(),
            active_node: None,
            device_config: None,
            firmware_version: None,
            reading: None,
            latest_by_node: std::collections::HashMap::new(),
            history: Vec::new(),
            history_len: 0,
            daily_average: None,
            status_message: String::new(),
            last_error: String::new(),
            last_update: None,
            connected_since: None,
            scanning: false,
            toasts: Vec::new(),
            data_dir: String::new(),
            seen_config_seq: u64::MAX,
            seen_reading_seq: 0,
            smooth_moisture: 0.0,
            last_frame: Instant::now(),
            threshold_input: 30,
            cooldown_minutes: 30,
            alert_enabled: true,
            node_name_input: String::new(),
            dry_input: "3200".to_string(),
            wet_input: "1400".to_string(),
            cfg_sampling_ms: 5000,
            cfg_sleep_ms: 0,
            cfg_lcd_enabled: true,
            cfg_lcd_address: "0x27".to_string(),
            cfg_wet_recovery: 40,
            last_sent_threshold: 30,
            pref_notif_enabled: true,
            pref_notify_dry: true,
            pref_notify_recovered: true,
            pref_notify_error: true,
            pref_notify_disconnect: true,
            pref_cooldown_secs: 300,
            pref_max_history: 2000,
            pref_background_on_close: true,
            pref_default_threshold: 30,
            pref_default_cooldown: 1800,
        };
        app.sync_prefs_form();
        let now = Instant::now();
        app.snapshot(now);
        app
    }

    fn snapshot(&mut self, now: Instant) {
        let s = self.engine.shared.lock().unwrap();
        self.connection = s.connection.clone();
        self.nodes = s.nodes.clone();
        self.selected_node = s.selected_node.clone();
        self.active_node = s.active_node.clone();
        self.device_config = s.device_config.clone();
        self.firmware_version = s.firmware_version.clone();
        self.reading = s.reading.clone();
        self.latest_by_node = s.latest_by_node.clone();
        self.history = s.history.clone();
        self.history_len = s.history_len;
        self.daily_average = s.daily_average;
        self.status_message = s.status_message.clone();
        self.last_error = s.last_error.clone();
        self.last_update = s.last_update;
        self.connected_since = s.connected_since;
        self.scanning = s.scanning;
        self.data_dir = s.data_dir.clone();
        self.toasts = s
            .toasts
            .iter()
            .filter(|t| {
                now.saturating_duration_since(t.created).as_secs_f32() <= TOAST_LIFETIME_SECS
            })
            .cloned()
            .collect();
        let config_seq = s.config_seq;
        let reading_seq = s.reading_seq;
        drop(s);

        if config_seq != self.seen_config_seq {
            self.seen_config_seq = config_seq;
            self.reload_node_configs();
            self.sync_inputs_from_device();
        }
        self.seen_reading_seq = reading_seq;
    }

    fn reload_node_configs(&mut self) {
        let config = self.store.load_config();
        self.node_configs = config.nodes;
        if let Some(id) = &self.selected_node {
            if let Some(node) = self.node_configs.iter().find(|n| &n.id == id) {
                if node.dry_threshold != self.last_sent_threshold {
                    self.threshold_input = node.dry_threshold;
                    self.last_sent_threshold = node.dry_threshold;
                }
                self.cooldown_minutes = (node.alert_cooldown_secs / 60).clamp(1, 24 * 7) as u32;
                self.alert_enabled = node.alert_enabled;
                self.node_name_input = node.name.clone();
            }
        }
    }

    fn sync_inputs_from_device(&mut self) {
        if let Some(c) = self.device_config.clone() {
            self.dry_input = c.dry.to_string();
            self.wet_input = c.wet.to_string();
            self.cfg_sampling_ms = c.sampling_interval_ms;
            self.cfg_sleep_ms = c.sleep_interval_ms;
            self.cfg_lcd_enabled = c.lcd_enabled;
            self.cfg_lcd_address = format!("0x{:02X}", c.lcd_address);
            self.cfg_wet_recovery = c.wet_recovery;
        }
    }

    fn sync_prefs_form(&mut self) {
        let p = &self.prefs;
        self.pref_notif_enabled = p.notifications_enabled;
        self.pref_notify_dry = p.notify_dry;
        self.pref_notify_recovered = p.notify_recovered;
        self.pref_notify_error = p.notify_sensor_error;
        self.pref_notify_disconnect = p.notify_disconnect;
        self.pref_cooldown_secs = p.notification_cooldown_secs.min(u32::MAX as u64) as u32;
        self.pref_max_history = p.max_history_points.min(u32::MAX as usize) as u32;
        self.pref_background_on_close = p.background_on_close;
        self.pref_default_threshold = p.default_dry_threshold;
        self.pref_default_cooldown = p.default_alert_cooldown_secs.min(u32::MAX as u64) as u32;
    }

    fn save_prefs(&mut self) {
        self.prefs.notifications_enabled = self.pref_notif_enabled;
        self.prefs.notify_dry = self.pref_notify_dry;
        self.prefs.notify_recovered = self.pref_notify_recovered;
        self.prefs.notify_sensor_error = self.pref_notify_error;
        self.prefs.notify_disconnect = self.pref_notify_disconnect;
        self.prefs.notification_cooldown_secs = self.pref_cooldown_secs as u64;
        self.prefs.max_history_points = self.pref_max_history as usize;
        self.prefs.background_on_close = self.pref_background_on_close;
        self.prefs.default_dry_threshold = self.pref_default_threshold;
        self.prefs.default_alert_cooldown_secs = self.pref_default_cooldown as u64;
        // The engine owns the config file; it persists on UpdatePrefs.
        self.engine.send(UiCommand::UpdatePrefs(self.prefs.clone()));
    }

    fn selected_threshold(&self) -> u8 {
        self.node_configs
            .iter()
            .find(|n| Some(n.id.as_str()) == self.selected_node.as_deref())
            .map(|n| n.dry_threshold)
            .unwrap_or(self.threshold_input)
    }

    fn connection_visual(&self) -> (&'static str, Color32, bool) {
        match &self.connection {
            ConnectionState::Disconnected => ("BLE Idle", SLATE, false),
            ConnectionState::Scanning => ("BLE Scan: Active", MOSS, true),
            ConnectionState::Connecting => ("Connecting…", AMBER, true),
            ConnectionState::Connected => ("Connected", SAGE, true),
            ConnectionState::Reconnecting => ("Reconnecting…", AMBER, true),
            ConnectionState::Error(_) => ("BLE Error", TERRA, false),
        }
    }

    fn ui_form_message(&self, ui: &mut Ui) {
        if let Some((ok, msg)) = &self.form_message {
            let col = if *ok { SAGE } else { TERRA };
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
            ui.painter().rect_filled(rect, 8.0, with_alpha(col, 18));
            ui.painter()
                .rect_stroke(rect, 8.0, Stroke::new(1.0_f32, with_alpha(col, 90)));
            ui.painter().text(
                Pos2::new(rect.left() + 12.0, rect.center().y),
                Align2::LEFT_CENTER,
                msg,
                egui::FontId::proportional(12.0),
                darken(col, 0.2),
            );
        }
    }

    // ---- Header ----------------------------------------------------------------

    fn ui_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            // Leaf mark + title.
            let (mark, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
            ui.painter().circle_filled(mark.center(), 6.0, SAGE);
            ui.painter()
                .circle_filled(mark.center() + vec2(2.0, -2.0), 2.4, Color32::WHITE);

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    RichText::new("ESP32 Soil Moisture BLE Monitor")
                        .size(17.0)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    RichText::new("SoilSense · direct BLE · local-only telemetry")
                        .size(11.0)
                        .color(MUTED),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::button(ui, "Quit", widgets::ButtonStyle::Soft, true).clicked() {
                    self.quitting = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if widgets::button(ui, "—", widgets::ButtonStyle::Soft, true).clicked() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                let (label, color, pulsing) = self.connection_visual();
                let connected_count = if matches!(self.connection, ConnectionState::Connected) {
                    1
                } else {
                    0
                };
                let status_text = format!(
                    "{label}  •  {} node{} connected  •  portable data",
                    connected_count,
                    if connected_count == 1 { "" } else { "s" }
                );
                ui.horizontal(|ui| {
                    let t = ui.input(|i| i.time) as f32;
                    let pulse = if pulsing {
                        0.5 + 0.5 * (t * 2.6).sin()
                    } else {
                        0.0
                    };
                    let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter()
                        .circle_filled(dot.center(), 4.0 + pulse * 1.5, color);
                    ui.label(RichText::new(status_text).size(11.5).color(MUTED));
                });
            });
        });
    }

    // ---- Sidebar -----------------------------------------------------------------

    fn ui_sidebar(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("BLE NODES ({})", self.nodes.len()))
                    .size(12.0)
                    .strong()
                    .color(MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::button(ui, "Scan", widgets::ButtonStyle::Soft, true).clicked() {
                    self.engine.send(UiCommand::Scan);
                }
            });
        });
        ui.add_space(6.0);

        // Reserve room for the bottom utility block so the list never pushes
        // it out of the panel.
        let list_h = (ui.available_height() - 150.0).max(120.0);

        let nodes = self.nodes.clone();
        let selected = self.selected_node.clone();
        let active = self.active_node.clone();
        let connected = matches!(self.connection, ConnectionState::Connected);
        let reconnecting = matches!(
            self.connection,
            ConnectionState::Reconnecting | ConnectionState::Connecting
        );
        let latest = self.latest_by_node.clone();
        let thresholds: std::collections::HashMap<String, u8> = self
            .node_configs
            .iter()
            .map(|n| (n.id.clone(), n.dry_threshold))
            .collect();

        ScrollArea::vertical()
            .id_source("node_list")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if nodes.is_empty() {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(if self.scanning {
                            "Listening for SoilSense advertisements…"
                        } else {
                            "No nodes yet.\nPress Scan to discover BLE nodes."
                        })
                        .size(12.0)
                        .color(DIM),
                    );
                }
                for n in &nodes {
                    let is_selected = selected.as_deref() == Some(n.id.as_str());
                    let moisture = latest.get(&n.id).map(|r| r.moisture_percent);
                    let dry = moisture
                        .map(|m| m < thresholds.get(&n.id).copied().unwrap_or(30))
                        .unwrap_or(false);
                    let (state_label, state_color) =
                        if Some(n.id.as_str()) == active.as_deref() && connected {
                            ("Connected", SAGE)
                        } else if Some(n.id.as_str()) == active.as_deref() && reconnecting {
                            ("Reconnecting", AMBER)
                        } else if n.discovered {
                            ("In range", MOSS)
                        } else if n.known {
                            ("Saved", SLATE)
                        } else {
                            ("New", DIM)
                        };
                    let data = NodeCardData {
                        name: &n.name,
                        id: &n.id,
                        rssi: n.rssi,
                        moisture,
                        state_label,
                        state_color,
                        dry,
                    };
                    if widgets::node_card(ui, width, &data, is_selected).clicked() {
                        self.selected_node = Some(n.id.clone());
                        self.engine.send(UiCommand::SelectNode(n.id.clone()));
                        self.form_message = None;
                    }
                    ui.add_space(6.0);
                }
            });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        // Bottom utilities.
        ui.label(
            RichText::new("BLE Adapter")
                .size(10.5)
                .strong()
                .color(MUTED),
        );
        ui.label(RichText::new("Windows Bluetooth LE").size(11.0).color(TEXT));
        ui.add_space(4.0);
        ui.label(
            RichText::new("Portable data")
                .size(10.5)
                .strong()
                .color(MUTED),
        );
        let dir_label = self.data_dir.clone();
        let short: String = dir_label.chars().take(40).collect();
        ui.label(
            RichText::new(if dir_label.chars().count() > 40 {
                format!("…{short}")
            } else {
                short
            })
            .size(10.0)
            .monospace()
            .color(DIM),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Default threshold for new nodes")
                .size(10.5)
                .color(MUTED),
        );
        let mut def_t = self.pref_default_threshold;
        if ui
            .add(
                egui::DragValue::new(&mut def_t)
                    .clamp_range(0..=100)
                    .suffix("%"),
            )
            .changed()
        {
            self.pref_default_threshold = def_t;
            self.save_prefs();
        }
    }

    // ---- Main workspace ---------------------------------------------------------------

    fn ui_workspace(&mut self, ui: &mut Ui) {
        let Some(node_id) = self.selected_node.clone() else {
            theme::card_frame().show(ui, |ui| {
                ui.add_space(24.0);
                ui.label(
                    RichText::new("No node selected")
                        .size(16.0)
                        .strong()
                        .color(TEXT),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Scan for ESP32 SoilSense nodes, pick one from the sidebar, then connect to start receiving live moisture telemetry over BLE.")
                        .size(12.5)
                        .color(MUTED),
                );
                ui.add_space(10.0);
                if widgets::button(ui, "Scan for nodes", widgets::ButtonStyle::Primary, true)
                    .clicked()
                {
                    self.engine.send(UiCommand::Scan);
                }
                ui.add_space(24.0);
            });
            return;
        };

        let node_name = self
            .nodes
            .iter()
            .find(|n| n.id == node_id)
            .map(|n| n.name.clone())
            .unwrap_or_else(|| node_id.clone());
        let connected = matches!(self.connection, ConnectionState::Connected)
            && self.active_node.as_deref() == Some(node_id.as_str());
        let connecting = matches!(self.connection, ConnectionState::Connecting)
            && self.active_node.as_deref() == Some(node_id.as_str());
        let reconnecting = matches!(self.connection, ConnectionState::Reconnecting)
            && self.active_node.as_deref() == Some(node_id.as_str());
        let is_active_node = connected || connecting || reconnecting;

        self.ui_node_header(
            ui,
            &node_name,
            &node_id,
            connected,
            connecting,
            reconnecting,
            is_active_node,
        );
        ui.add_space(10.0);
        self.ui_gauge_and_thresholds(ui, &node_id);
        ui.add_space(10.0);
        self.ui_trend_chart(ui);
        ui.add_space(10.0);
        self.ui_stat_strip(ui);
        ui.add_space(10.0);
        self.ui_device_configuration(ui, connected);
        ui.add_space(10.0);
        self.ui_alerts_preferences(ui);
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_node_header(
        &mut self,
        ui: &mut Ui,
        node_name: &str,
        node_id: &str,
        connected: bool,
        connecting: bool,
        reconnecting: bool,
        is_active: bool,
    ) {
        theme::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new(node_name.to_string())
                            .size(19.0)
                            .strong()
                            .color(TEXT),
                    );
                    let last_sync = self
                        .last_update
                        .map(|t| format_time_ago(t.elapsed()))
                        .unwrap_or_else(|| "never".to_string());
                    let fw = self
                        .firmware_version
                        .clone()
                        .unwrap_or_else(|| "—".to_string());
                    ui.label(
                        RichText::new(format!(
                            "Last sync: {last_sync}  •  {node_id}  •  firmware {fw}"
                        ))
                        .size(11.5)
                        .color(MUTED),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.history_len > 0
                        && widgets::button(ui, "Export CSV", widgets::ButtonStyle::Soft, true)
                            .clicked()
                    {
                        self.export_csv(node_id);
                    }
                    if widgets::button(ui, "Sync Now", widgets::ButtonStyle::Soft, connected)
                        .clicked()
                    {
                        self.engine.send(UiCommand::Sync);
                        self.form_message =
                            Some((true, "Reading latest snapshot from node…".to_string()));
                    }
                    if connected {
                        if widgets::button(ui, "Disconnect", widgets::ButtonStyle::Danger, true)
                            .clicked()
                        {
                            self.engine.send(UiCommand::Disconnect);
                        }
                    } else if widgets::button(
                        ui,
                        if connecting || reconnecting {
                            "Reconnecting…"
                        } else {
                            "Connect"
                        },
                        widgets::ButtonStyle::Primary,
                        !is_active,
                    )
                    .clicked()
                    {
                        self.last_error.clear();
                        self.engine.send(UiCommand::Connect(node_id.to_string()));
                    }
                });
            });

            if reconnecting {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Link lost — retrying with backoff. Data shown is the last received.",
                    )
                    .size(11.5)
                    .color(darken(AMBER, 0.25)),
                );
            }
            if !self.last_error.is_empty() && !is_active {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Error: {}", self.last_error))
                        .size(11.5)
                        .color(TERRA),
                );
            }
            if !self.status_message.is_empty() {
                ui.add_space(2.0);
                ui.label(RichText::new(&self.status_message).size(10.5).color(DIM));
            }
        });
    }

    fn ui_gauge_and_thresholds(&mut self, ui: &mut Ui, node_id: &str) {
        let threshold = self.selected_threshold();
        let avail = ui.available_width();
        if avail >= 700.0 {
            let gauge_w = 380.0f32.min((avail - 10.0) * 0.55);
            ui.horizontal(|ui| {
                self.ui_gauge_card(ui, gauge_w);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.set_width((avail - gauge_w - 10.0).max(280.0));
                    self.ui_threshold_card(ui, node_id);
                });
            });
        } else {
            self.ui_gauge_card(ui, avail);
            ui.add_space(10.0);
            self.ui_threshold_card(ui, node_id);
        }
    }

    fn ui_gauge_card(&mut self, ui: &mut Ui, gauge_w: f32) {
        let threshold = self.selected_threshold();
        let moisture = self.reading.as_ref().map(|r| r.moisture_percent as f32);
        let has_data = self.reading.is_some();
        let dry = has_data && moisture.unwrap_or(0.0) < threshold as f32;

        theme::card_frame().show(ui, |ui| {
            ui.set_width(gauge_w);
            widgets::section_title(ui, "Current Soil Moisture", "live BLE reading");
            ui.add_space(4.0);
            let (status_label, status_color) = match (has_data, dry) {
                (false, _) => ("No data", DIM),
                (true, true) => ("Dry Alert", TERRA),
                (true, false) => {
                    let m = moisture.unwrap_or(0.0);
                    if m < threshold as f32 + 15.0 {
                        ("Moderate", darken(AMBER, 0.3))
                    } else {
                        ("Optimal", SAGE)
                    }
                }
            };
            widgets::gauge(
                ui,
                gauge_w - 44.0,
                self.smooth_moisture,
                threshold,
                has_data,
                dry,
                status_label,
                status_color,
            );
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let raw = self
                    .reading
                    .as_ref()
                    .map(|r| r.raw_adc.to_string())
                    .unwrap_or_else(|| "—".to_string());
                ui.label(RichText::new("Raw ADC: ").size(11.5).color(MUTED));
                ui.label(RichText::new(raw).size(12.0).monospace().color(TEXT));
                ui.add_space(10.0);
                let st = self
                    .reading
                    .as_ref()
                    .map(|r| r.status.label())
                    .unwrap_or("—");
                ui.label(RichText::new("Status: ").size(11.5).color(MUTED));
                ui.label(RichText::new(st).size(12.0).color(TEXT));
            });
        });
    }

    fn ui_threshold_card(&mut self, ui: &mut Ui, node_id: &str) {
        let threshold = self.selected_threshold();
        theme::card_frame().show(ui, |ui| {
            widgets::section_title(
                ui,
                "Moisture Thresholds",
                &format!("Dry soil alert below {threshold}%"),
            );
            ui.add_space(6.0);

            // Band visualization: dry zone vs optimal zone.
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
            let dry_w = rect.width() * (threshold as f32 / 100.0);
            let dry_rect = Rect::from_min_size(rect.min, vec2(dry_w, rect.height()));
            let ok_rect = Rect::from_min_max(pos2(rect.left() + dry_w, rect.top()), rect.max);
            ui.painter()
                .rect_filled(dry_rect, 6.0, with_alpha(TERRA, 40));
            ui.painter().rect_filled(ok_rect, 6.0, with_alpha(SAGE, 36));
            ui.painter().text(
                pos2(dry_rect.center().x, rect.center().y),
                Align2::CENTER_CENTER,
                format!("Dry: <{threshold}%"),
                FontId::proportional(9.5),
                darken(TERRA, 0.25),
            );
            if ok_rect.width() > 90.0 {
                ui.painter().text(
                    pos2(ok_rect.center().x, rect.center().y),
                    Align2::CENTER_CENTER,
                    format!("Optimal: {threshold}–100%"),
                    FontId::proportional(9.5),
                    darken(SAGE, 0.2),
                );
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let mut t = self.threshold_input;
                if ui
                    .add(
                        egui::Slider::new(&mut t, 0..=100)
                            .suffix("%")
                            .show_value(false),
                    )
                    .changed()
                {
                    self.threshold_input = t;
                }
                let mut numeric = self.threshold_input as i32;
                if ui
                    .add(
                        egui::DragValue::new(&mut numeric)
                            .clamp_range(0..=100)
                            .suffix("%")
                            .fixed_decimals(0),
                    )
                    .changed()
                {
                    self.threshold_input = numeric.clamp(0, 100) as u8;
                }
            });
            // Commit the threshold when the drag settles (pointer release or
            // Enter), so dragging does not write on every frame.
            let settled = self.threshold_input != self.last_sent_threshold;
            let want_send = settled
                && (ui.input(|i| i.pointer.any_released())
                    || ui.input(|i| i.keys_down.contains(&egui::Key::Enter)));
            if want_send {
                self.last_sent_threshold = self.threshold_input;
                self.engine.send(UiCommand::SetNodeThreshold(
                    node_id.to_string(),
                    self.threshold_input,
                ));
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let wet_rec = self.cfg_wet_recovery.max(threshold.saturating_add(1));
                if widgets::button(
                    ui,
                    "Push to node",
                    widgets::ButtonStyle::Primary,
                    self.device_config.is_some(),
                )
                .clicked()
                {
                    self.last_sent_threshold = self.threshold_input;
                    self.engine.send(UiCommand::PushThresholds(
                        node_id.to_string(),
                        self.threshold_input,
                        wet_rec,
                    ));
                    self.form_message = Some((
                        true,
                        format!(
                            "Pushing thresholds (dry {}%, recovery {}%) to node…",
                            self.threshold_input, wet_rec
                        ),
                    ));
                }
                if widgets::button(
                    ui,
                    "Save on node",
                    widgets::ButtonStyle::Soft,
                    self.device_config.is_some(),
                )
                .clicked()
                {
                    self.engine.send(UiCommand::SendCommand(
                        protocol::CMD_SAVE_SETTINGS.to_string(),
                    ));
                    self.form_message = Some((true, "Save-to-NVS requested.".to_string()));
                }
            });

            ui.add_space(8.0);
            let mut alert_on = self.alert_enabled;
            if widgets::toggle(ui, &mut alert_on, "Dry-soil toast alerts").changed() {
                self.alert_enabled = alert_on;
                self.send_node_alerts_update(node_id);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Cooldown").size(11.5).color(MUTED));
                let mut cd = self.cooldown_minutes;
                if ui
                    .add(
                        egui::DragValue::new(&mut cd)
                            .clamp_range(1..=10080)
                            .suffix(" min"),
                    )
                    .changed()
                {
                    self.cooldown_minutes = cd;
                    self.send_node_alerts_update(node_id);
                }
                ui.label(
                    RichText::new("between repeat alerts while dry")
                        .size(10.5)
                        .color(DIM),
                );
            });
            self.ui_form_message(ui);
        });
    }

    fn send_node_alerts_update(&mut self, node_id: &str) {
        let cfg = NodeConfig {
            id: node_id.to_string(),
            name: self.node_name_input.clone(),
            name_custom: false,
            dry_threshold: self.selected_threshold(),
            alert_enabled: self.alert_enabled,
            alert_cooldown_secs: (self.cooldown_minutes as u64) * 60,
        };
        self.engine.send(UiCommand::UpdateNodeAlerts(cfg));
    }

    fn ui_trend_chart(&mut self, ui: &mut Ui) {
        let threshold = self.selected_threshold();
        theme::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::section_title(
                    ui,
                    "Historical Moisture Trend",
                    &format!(
                        "{} stored readings · {} shown",
                        self.history_len,
                        self.history.len()
                    ),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for range in TrendRange::ALL.iter().rev() {
                        if widgets::button(
                            ui,
                            range.label(),
                            if self.trend_range == *range {
                                widgets::ButtonStyle::Primary
                            } else {
                                widgets::ButtonStyle::Soft
                            },
                            true,
                        )
                        .clicked()
                        {
                            self.trend_range = *range;
                        }
                    }
                });
            });
            ui.add_space(6.0);

            let now = chrono::Local::now().timestamp_millis();
            let readings = filter_range(&self.history, self.trend_range, now);
            widgets::trend_chart(ui, &readings, self.trend_range.title(), threshold, 190.0);
        });
    }

    fn ui_stat_strip(&mut self, ui: &mut Ui) {
        let threshold = self.selected_threshold();
        let raw = self
            .reading
            .as_ref()
            .map(|r| r.raw_adc.to_string())
            .unwrap_or_else(|| "—".to_string());
        let rssi = self
            .nodes
            .iter()
            .find(|n| Some(n.id.as_str()) == self.selected_node.as_deref())
            .and_then(|n| n.rssi)
            .map(|v| format!("{v} dBm"))
            .unwrap_or_else(|| "—".to_string());
        let sampling = self
            .device_config
            .as_ref()
            .map(|c| format!("{} ms", c.sampling_interval_ms))
            .unwrap_or_else(|| "—".to_string());
        let last_packet = self
            .reading
            .as_ref()
            .map(|r| {
                r.epoch_ms()
                    .map(|t| format_time_ago(Duration::from_millis((now_ms() - t).max(0) as u64)))
                    .unwrap_or_else(|| "—".to_string())
            })
            .unwrap_or_else(|| "—".to_string());
        let daily = self
            .daily_average
            .map(|v| format!("{v:.1}%"))
            .unwrap_or_else(|| "—".to_string());
        let watering = match self.reading.as_ref().map(|r| r.moisture_percent) {
            Some(m) if m < threshold => "Yes".to_string(),
            Some(m) if m < threshold.saturating_add(5) => "Soon".to_string(),
            Some(_) => "No".to_string(),
            None => "—".to_string(),
        };

        let tile_w = ((ui.available_width() - 50.0) / 6.0).max(120.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            widgets::stat_tile(ui, tile_w, "RAW ADC", &raw, "12-bit probe", MOSS);
            widgets::stat_tile(ui, tile_w, "BLE LINK", &rssi, "last advertisement", SAGE);
            widgets::stat_tile(ui, tile_w, "SAMPLING", &sampling, "device interval", TERRA);
            widgets::stat_tile(
                ui,
                tile_w,
                "LAST PACKET",
                &last_packet,
                "received by app",
                AMBER,
            );
            widgets::stat_tile(ui, tile_w, "DAILY AVERAGE", &daily, "last 24 h", SAGE);
            widgets::stat_tile(
                ui,
                tile_w,
                "WATERING NEEDED",
                &watering,
                &format!("threshold {threshold}%"),
                TERRA,
            );
        });
    }

    fn ui_device_configuration(&mut self, ui: &mut Ui, connected: bool) {
        let header = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            egui::Id::new("device_config"),
            self.show_config,
        )
        .show_header(ui, |ui| {
            widgets::section_title(
                ui,
                "Device Configuration",
                "calibration · thresholds · intervals · LCD (written over BLE)",
            );
        });
        self.show_config = header.is_open();
        if header.is_open() {
            header.body(|ui| {
                let current_raw = self.reading.as_ref().map(|r| r.raw_adc);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Current raw ADC").size(12.5).color(MUTED));
                    ui.label(
                        RichText::new(
                            current_raw
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| "—".to_string()),
                        )
                        .size(15.0)
                        .monospace()
                        .strong()
                        .color(SAGE),
                    );
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Dry raw (0–4095)").size(12.5).color(TEXT));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.dry_input)
                            .desired_width(80.0)
                            .hint_text("3200"),
                    );
                    if widgets::button(
                        ui,
                        "Use current",
                        widgets::ButtonStyle::Soft,
                        connected && current_raw.is_some(),
                    )
                    .clicked()
                    {
                        if let Some(v) = current_raw {
                            self.dry_input = v.to_string();
                        }
                    }
                    if widgets::button(
                        ui,
                        "Set dry here",
                        widgets::ButtonStyle::Soft,
                        connected,
                    )
                    .clicked()
                    {
                        self.engine
                            .send(UiCommand::SendCommand(protocol::CMD_SET_DRY_HERE.to_string()));
                        self.form_message =
                            Some((true, "Dry calibration set from current reading.".to_string()));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Wet raw (0–4095)").size(12.5).color(TEXT));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.wet_input)
                            .desired_width(80.0)
                            .hint_text("1400"),
                    );
                    if widgets::button(
                        ui,
                        "Use current",
                        widgets::ButtonStyle::Soft,
                        connected && current_raw.is_some(),
                    )
                    .clicked()
                    {
                        if let Some(v) = current_raw {
                            self.wet_input = v.to_string();
                        }
                    }
                    if widgets::button(
                        ui,
                        "Set wet here",
                        widgets::ButtonStyle::Soft,
                        connected,
                    )
                    .clicked()
                    {
                        self.engine
                            .send(UiCommand::SendCommand(protocol::CMD_SET_WET_HERE.to_string()));
                        self.form_message =
                            Some((true, "Wet calibration set from current reading.".to_string()));
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Sampling interval").size(12.5).color(MUTED));
                    ui.add(
                        egui::DragValue::new(&mut self.cfg_sampling_ms)
                            .clamp_range(1000..=3_600_000)
                            .speed(100.0)
                            .suffix(" ms"),
                    );
                    ui.label(RichText::new("Sleep interval").size(12.5).color(MUTED));
                    ui.add(
                        egui::DragValue::new(&mut self.cfg_sleep_ms)
                            .clamp_range(0..=3_600_000)
                            .speed(100.0)
                            .suffix(" ms"),
                    );
                    ui.label(RichText::new("0 = off").size(10.5).color(DIM));
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.cfg_lcd_enabled, "LCD enabled");
                    ui.label(RichText::new("I²C address").size(12.5).color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg_lcd_address)
                            .desired_width(60.0)
                            .hint_text("0x27"),
                    );
                    ui.label(RichText::new("Wet recovery").size(12.5).color(MUTED));
                    let mut wr = self.cfg_wet_recovery as i32;
                    if ui
                        .add(egui::DragValue::new(&mut wr).clamp_range(0..=100).suffix("%"))
                        .changed()
                    {
                        self.cfg_wet_recovery = wr.clamp(0, 100) as u8;
                    }
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if widgets::button(
                        ui,
                        "Apply settings",
                        widgets::ButtonStyle::Primary,
                        connected,
                    )
                    .clicked()
                    {
                        match self.build_config_from_inputs() {
                            Ok(cfg) => {
                                self.engine.send(UiCommand::WriteConfig(cfg));
                                self.form_message = Some((
                                    true,
                                    "Settings sent to node; waiting for confirmation…".to_string(),
                                ));
                            }
                            Err(e) => self.form_message = Some((false, e)),
                        }
                    }
                    if widgets::button(
                        ui,
                        "Apply calibration",
                        widgets::ButtonStyle::Soft,
                        connected,
                    )
                    .clicked()
                    {
                        match calibration_inputs(&self.dry_input, &self.wet_input) {
                            Ok((dry, wet)) => {
                                self.engine
                                    .send(UiCommand::WriteCalibration(dry, wet));
                                self.form_message = Some((
                                    true,
                                    format!("Sending calibration (dry={dry}, wet={wet})…"),
                                ));
                            }
                            Err(e) => self.form_message = Some((false, e)),
                        }
                    }
                    if widgets::button(
                        ui,
                        "Reset defaults",
                        widgets::ButtonStyle::Soft,
                        connected,
                    )
                    .clicked()
                    {
                        self.engine
                            .send(UiCommand::SendCommand(protocol::CMD_RESET_DEFAULTS.to_string()));
                        self.form_message = Some((
                            true,
                            "Reset-to-defaults requested; device config will reload.".to_string(),
                        ));
                    }
                });

                self.ui_form_message(ui);
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Calibration is an empirical linear map (dry→wet, reversed sensors supported); moisture % is computed by the firmware, not a laboratory measurement.",
                    )
                    .size(10.5)
                    .color(DIM),
                );
            });
        }
    }

    fn ui_alerts_preferences(&mut self, ui: &mut Ui) {
        let header = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            egui::Id::new("alerts_prefs"),
            self.show_prefs,
        )
        .show_header(ui, |ui| {
            widgets::section_title(
                ui,
                "Alerts & Preferences",
                "Windows toasts · cooldowns · background operation",
            );
        });
        self.show_prefs = header.is_open();
        if header.is_open() {
            header.body(|ui| {
                let mut changed = false;
                changed |= widgets_toggle_row(
                    ui,
                    &mut self.pref_notif_enabled,
                    "Enable local notifications",
                );
                ui.add_enabled_ui(self.pref_notif_enabled, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        changed |= widgets_toggle_row(ui, &mut self.pref_notify_dry, "Dry soil");
                        changed |=
                            widgets_toggle_row(ui, &mut self.pref_notify_recovered, "Recovered");
                        changed |=
                            widgets_toggle_row(ui, &mut self.pref_notify_error, "Sensor error");
                        changed |= widgets_toggle_row(
                            ui,
                            &mut self.pref_notify_disconnect,
                            "Disconnect",
                        );
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Session cooldown").size(12.0).color(MUTED));
                    let mut cd = self.pref_cooldown_secs;
                    if ui
                        .add(egui::DragValue::new(&mut cd).clamp_range(0..=86400).suffix(" s"))
                        .changed()
                    {
                        self.pref_cooldown_secs = cd;
                        changed = true;
                    }
                    ui.label(RichText::new("max history").size(12.0).color(MUTED));
                    let mut mh = self.pref_max_history;
                    if ui
                        .add(egui::DragValue::new(&mut mh).clamp_range(100..=20000).speed(50.0))
                        .changed()
                    {
                        self.pref_max_history = mh;
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Default new-node threshold").size(12.0).color(MUTED));
                    let mut t = self.pref_default_threshold;
                    if ui
                        .add(egui::DragValue::new(&mut t).clamp_range(0..=100).suffix("%"))
                        .changed()
                    {
                        self.pref_default_threshold = t;
                        changed = true;
                    }
                    ui.label(RichText::new("Default cooldown").size(12.0).color(MUTED));
                    let mut c = self.pref_default_cooldown;
                    if ui
                        .add(egui::DragValue::new(&mut c).clamp_range(60..=604800).suffix(" s"))
                        .changed()
                    {
                        self.pref_default_cooldown = c;
                        changed = true;
                    }
                });
                changed |= widgets_toggle_row(
                    ui,
                    &mut self.pref_background_on_close,
                    "Keep running in background when window is closed (minimize to taskbar)",
                );
                if changed {
                    self.save_prefs();
                }
                ui.label(
                    RichText::new(
                        "Dry alerts use each node's own threshold/cooldown (see Thresholds card). Background mode is a normal minimized window — no service, no tray icon, no auto-start.",
                    )
                    .size(10.5)
                    .color(DIM),
                );
                if self.history_len > 0 {
                    if let Some(node_id) = self.selected_node.clone() {
                        if widgets::button(
                            ui,
                            "Clear this node's history",
                            widgets::ButtonStyle::Soft,
                            true,
                        )
                        .clicked()
                        {
                            self.engine.send(UiCommand::ClearHistory(node_id));
                            self.form_message =
                                Some((true, "History cleared.".to_string()));
                        }
                    }
                }
                self.ui_form_message(ui);
            });
        }
    }

    fn build_config_from_inputs(&self) -> Result<DeviceConfig, String> {
        let lcd_addr = parse_lcd_address(&self.cfg_lcd_address)?;
        let mut cfg = self.device_config.clone().unwrap_or_default();
        cfg.sampling_interval_ms = self.cfg_sampling_ms;
        cfg.sleep_interval_ms = self.cfg_sleep_ms;
        cfg.lcd_enabled = self.cfg_lcd_enabled;
        cfg.lcd_address = lcd_addr;
        cfg.wet_recovery = self.cfg_wet_recovery;
        cfg.validate()?;
        Ok(cfg)
    }

    fn export_csv(&mut self, node_id: &str) {
        let hist = self.history.clone();
        if hist.is_empty() {
            self.form_message = Some((false, "No history to export yet.".to_string()));
            return;
        }
        let fname = format!(
            "soilsense-export-{}-{}.csv",
            node_id,
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let path = std::path::Path::new(&self.data_dir).join(fname);
        let rows: Vec<(&str, &Reading)> = hist.iter().map(|r| (node_id, r)).collect();
        match self.store.export_csv(&rows, &path) {
            Ok(_) => {
                self.form_message = Some((
                    true,
                    format!("Exported {} rows to {}", hist.len(), path.display()),
                ));
            }
            Err(e) => self.form_message = Some((false, e)),
        }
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

        // Close-to-background: cancel close and minimize to the taskbar.
        if ctx.input(|i| i.viewport().close_requested())
            && self.prefs.background_on_close
            && !self.quitting
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        // Smooth gauge animation.
        let target = self
            .reading
            .as_ref()
            .map(|r| r.moisture_percent as f32)
            .unwrap_or(0.0);
        let k = 1.0 - (-dt * 7.0).exp();
        self.smooth_moisture += (target - self.smooth_moisture) * k;
        if (target - self.smooth_moisture).abs() < 0.05 {
            self.smooth_moisture = target;
        }
        let animating = (target - self.smooth_moisture).abs() > 0.05;

        let time = ctx.input(|i| i.time);
        theme::paint_background(ctx, time);

        egui::TopBottomPanel::top("header")
            .frame(
                Frame::none()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin {
                        left: 18.0,
                        right: 18.0,
                        top: 10.0,
                        bottom: 10.0,
                    }),
            )
            .show(ctx, |ui| self.ui_header(ui));

        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(272.0)
            .frame(
                Frame::none()
                    .fill(BG_BOTTOM)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin {
                        left: 14.0,
                        right: 14.0,
                        top: 12.0,
                        bottom: 12.0,
                    }),
            )
            .show(ctx, |ui| self.ui_sidebar(ui));

        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin {
                        left: 16.0,
                        right: 16.0,
                        top: 12.0,
                        bottom: 14.0,
                    }),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_source("workspace_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        self.ui_workspace(ui);
                    });
            });

        // Soft toast banners (bottom-right).
        if !self.toasts.is_empty() {
            let toasts = self.toasts.clone();
            egui::Area::new(egui::Id::new("toast_overlay"))
                .anchor(Align2::RIGHT_BOTTOM, vec2(-18.0, -18.0))
                .order(egui::Order::Foreground)
                .interactable(false)
                .show(ctx, |ui| {
                    widgets::toast_stack(ui, &toasts, now);
                });
        }

        // Repaint continuously only while something animates; otherwise a
        // slow heartbeat keeps the UI fresh without burning CPU.
        let busy = animating
            || !self.toasts.is_empty()
            || matches!(
                self.connection,
                ConnectionState::Scanning
                    | ConnectionState::Connecting
                    | ConnectionState::Reconnecting
            );
        if busy {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(1000));
        }
    }
}

// ---- Helpers ---------------------------------------------------------------------------

fn widgets_toggle_row(ui: &mut Ui, value: &mut bool, label: &str) -> bool {
    let mut v = *value;
    let resp = widgets::toggle(ui, &mut v, label);
    if resp.clicked() {
        *value = v;
        return true;
    }
    false
}

fn filter_range(readings: &[Reading], range: TrendRange, now: i64) -> Vec<Reading> {
    let cutoff = now - range.duration_secs() * 1000;
    readings
        .iter()
        .filter(|r| match r.epoch_ms() {
            Some(t) => t >= cutoff,
            None => true,
        })
        .cloned()
        .collect()
}

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

fn format_time_ago(d: Duration) -> String {
    let s = d.as_secs();
    if s < 60 {
        format!("{s}s ago")
    } else if s < 3600 {
        format!("{} min ago", s / 60)
    } else if s < 86400 {
        format!("{} h ago", s / 3600)
    } else {
        format!("{} d ago", s / 86400)
    }
}

fn calibration_inputs(dry: &str, wet: &str) -> Result<(u16, u16), String> {
    let dry = dry
        .trim()
        .parse::<u16>()
        .map_err(|_| "Dry value must be a number between 0 and 4095.".to_string())?;
    let wet = wet
        .trim()
        .parse::<u16>()
        .map_err(|_| "Wet value must be a number between 0 and 4095.".to_string())?;
    if dry > 4095 || wet > 4095 {
        return Err("Calibration raw values must be between 0 and 4095.".to_string());
    }
    if dry == wet {
        return Err("Dry and wet calibration must differ.".to_string());
    }
    if dry.abs_diff(wet) < 100 {
        return Err("Dry/wet separation must be at least 100 ADC counts.".to_string());
    }
    Ok((dry, wet))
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
