//! Background engine thread.
//!
//! Owns the BLE backend, the portable config, per-node history, the dry-alert
//! monitors, and notification cooldowns. The UI thread only reads a shared
//! snapshot and sends commands, so BLE I/O and disk writes never block the
//! UI. The engine keeps running while the window is minimized.

use crate::ble::{BleBackend, BleEvent, ConnectionState, DiscoveredDevice};
use crate::notifications::{show_local_notification, CooldownGate};
use crate::storage::config::{AppConfig, AppPreferences, DeviceConfig, NodeConfig};
use crate::storage::local_store::LocalStore;
use crate::telemetry::alerts::{AlertEvent, AlertMonitor};
use crate::telemetry::history::HistoryStore;
use crate::telemetry::reading::{Reading, SensorStatus};
use crate::ui::widgets::TOAST_LIFETIME_SECS;

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub title: String,
    pub body: String,
    pub kind: ToastKind,
    pub created: Instant,
}

/// UI-facing summary of one known/discovered sensor node.
#[derive(Debug, Clone)]
pub struct NodeInfo {
    pub id: String,
    pub name: String,
    pub rssi: Option<i16>,
    /// Present in the persisted config.
    pub known: bool,
    /// Seen in the current scan.
    pub discovered: bool,
}

pub struct SharedState {
    pub connection: ConnectionState,
    pub nodes: Vec<NodeInfo>,
    pub selected_node: Option<String>,
    /// Node the BLE link currently targets (connect/reconnect target).
    pub active_node: Option<String>,
    pub device_config: Option<DeviceConfig>,
    pub firmware_version: Option<String>,
    /// Latest reading for the selected node (stale if that node is not linked).
    pub reading: Option<Reading>,
    pub latest_by_node: HashMap<String, Reading>,
    /// Recent readings for the selected node (chart feed, newest last).
    pub history: Vec<Reading>,
    pub history_len: usize,
    pub daily_average: Option<f32>,
    pub status_message: String,
    pub last_error: String,
    pub last_update: Option<Instant>,
    pub connected_since: Option<Instant>,
    pub scanning: bool,
    pub toasts: VecDeque<Toast>,
    pub log: VecDeque<String>,
    pub data_dir: String,
    pub config_seq: u64,
    pub reading_seq: u64,
}

pub enum UiCommand {
    Scan,
    StopScan,
    SelectNode(String),
    Connect(String),
    Disconnect,
    Sync,
    SendCommand(String),
    WriteConfig(DeviceConfig),
    WriteCalibration(u16, u16),
    /// Push (dry_threshold, wet_recovery) to the device and mark the local
    /// threshold as user-chosen so device syncs no longer overwrite it.
    PushThresholds(String, u8, u8),
    WriteSampling(u32),
    WriteSleep(u32),
    UpdatePrefs(AppPreferences),
    /// Update local node config (name / alert toggle / cooldown).
    UpdateNodeAlerts(NodeConfig),
    /// Update the local dry threshold for a node (device push is separate).
    SetNodeThreshold(String, u8),
    ClearHistory(String),
}

pub struct EngineHandle {
    ui_tx: Sender<UiCommand>,
    pub shared: Arc<Mutex<SharedState>>,
}

impl EngineHandle {
    pub fn start() -> Self {
        let store = LocalStore::new();
        let mut config = store.load_config();
        if config.selected_node.is_none() {
            config.selected_node = config.nodes.first().map(|n| n.id.clone());
        }

        let mut history = HistoryStore::new(config.prefs.max_history_points);
        for (node_id, readings) in store.load_histories(config.selected_node.as_deref()) {
            for r in readings {
                history.push(&node_id, r);
            }
        }
        for node in &config.nodes {
            history.ensure_node(&node.id);
        }

        let mut nodes: Vec<NodeInfo> = config
            .nodes
            .iter()
            .map(|n| NodeInfo {
                id: n.id.clone(),
                name: n.name.clone(),
                rssi: None,
                known: true,
                discovered: false,
            })
            .collect();
        nodes.sort_by(|a, b| a.name.cmp(&b.name));

        let selected = config.selected_node.clone();
        let data_dir = store.base_dir().display().to_string();

        let mut initial = SharedState {
            connection: ConnectionState::Disconnected,
            nodes,
            selected_node: selected,
            active_node: None,
            device_config: None,
            firmware_version: None,
            reading: None,
            latest_by_node: HashMap::new(),
            history: Vec::new(),
            history_len: 0,
            daily_average: None,
            status_message: "Ready. Scan for SoilSense nodes.".to_string(),
            last_error: String::new(),
            last_update: None,
            connected_since: None,
            scanning: false,
            toasts: VecDeque::new(),
            log: VecDeque::new(),
            data_dir,
            config_seq: 0,
            reading_seq: 0,
        };
        refresh_selected_view(&mut initial, &history);

        let shared = Arc::new(Mutex::new(initial));
        let (ui_tx, ui_rx) = mpsc::channel();
        let shared_clone = Arc::clone(&shared);
        thread::Builder::new()
            .name("soilsense-engine".to_string())
            .spawn(move || engine_loop(ui_rx, shared_clone, config))
            .expect("failed to spawn engine thread");

        Self { ui_tx, shared }
    }

    pub fn send(&self, cmd: UiCommand) {
        let _ = self.ui_tx.send(cmd);
    }
}

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

fn engine_loop(ui_rx: Receiver<UiCommand>, shared: Arc<Mutex<SharedState>>, mut config: AppConfig) {
    #[cfg(target_os = "windows")]
    crate::ble::ensure_com_initialized();

    let (backend, ble_rx) = BleBackend::new();
    let store = LocalStore::new();

    // Authoritative in-memory histories (reloaded so the engine owns them).
    let mut history = HistoryStore::new(config.prefs.max_history_points);
    for (node_id, readings) in store.load_histories(None) {
        for r in readings {
            history.push(&node_id, r);
        }
    }
    for node in &config.nodes {
        history.ensure_node(&node.id);
    }

    let mut alerts = AlertMonitor::new();
    let mut error_gate = CooldownGate::new();
    let mut disconnect_gate = CooldownGate::new();
    // Nodes whose dry threshold the user changed locally; device config sync
    // will not overwrite these.
    let mut threshold_overridden: HashMap<String, ()> = HashMap::new();
    let mut last_history_save: HashMap<String, Instant> = HashMap::new();
    let mut was_connected = false;

    loop {
        // ---- UI commands ----------------------------------------------------
        while let Ok(cmd) = ui_rx.try_recv() {
            match cmd {
                UiCommand::Scan => {
                    set_status(&shared, "Scanning for SoilSense nodes...");
                    backend.start_scan();
                }
                UiCommand::StopScan => {
                    backend.stop_scan();
                    set_status(&shared, "Scan stopped.");
                }
                UiCommand::SelectNode(id) => {
                    {
                        let mut s = shared.lock().unwrap();
                        s.selected_node = Some(id.clone());
                        refresh_selected_view(&mut s, &history);
                    }
                    config.selected_node = Some(id);
                    let _ = store.save_config(&config);
                }
                UiCommand::Connect(id) => {
                    {
                        let mut s = shared.lock().unwrap();
                        s.active_node = Some(id.clone());
                        s.last_error.clear();
                    }
                    set_status(&shared, "Connecting...");
                    backend.connect(id);
                }
                UiCommand::Disconnect => {
                    backend.disconnect();
                }
                UiCommand::Sync => {
                    backend.refresh();
                }
                UiCommand::SendCommand(c) => {
                    backend.send_command(c);
                }
                UiCommand::WriteConfig(cfg) => match cfg.validate() {
                    Ok(_) => {
                        set_status(&shared, "Sending settings to node...");
                        backend.write_config(cfg);
                    }
                    Err(e) => record_error(&shared, e),
                },
                UiCommand::WriteCalibration(dry, wet) => {
                    let probe = DeviceConfig {
                        dry,
                        wet,
                        ..Default::default()
                    };
                    match probe.validate() {
                        Ok(_) => {
                            set_status(&shared, "Sending calibration to node...");
                            backend.write_calibration(dry, wet);
                        }
                        Err(e) => record_error(&shared, e),
                    }
                }
                UiCommand::PushThresholds(node_id, dry, wet_recovery) => {
                    threshold_overridden.insert(node_id.clone(), ());
                    {
                        let mut s = shared.lock().unwrap();
                        config.node_mut(&node_id).dry_threshold = dry;
                        if let Some(cfg) = &mut s.device_config {
                            cfg.dry_threshold = dry;
                            cfg.wet_recovery = wet_recovery;
                        }
                        s.config_seq += 1;
                    }
                    let _ = store.save_config(&config);
                    set_status(&shared, "Pushing thresholds to node...");
                    backend.write_thresholds(dry, wet_recovery);
                }
                UiCommand::WriteSampling(ms) => {
                    backend.write_sampling_interval(ms);
                }
                UiCommand::WriteSleep(ms) => {
                    backend.write_sleep_interval(ms);
                }
                UiCommand::UpdatePrefs(p) => {
                    config.prefs = p;
                    history.set_max_points(config.prefs.max_history_points);
                    let _ = store.save_config(&config);
                }
                UiCommand::UpdateNodeAlerts(node) => {
                    let id = node.id.clone();
                    let name = node.name.clone();
                    let alert_enabled = node.alert_enabled;
                    let cooldown = node.alert_cooldown_secs;
                    if let Some(existing) = config.nodes.iter_mut().find(|n| n.id == id) {
                        if existing.name != name {
                            existing.name = name.clone();
                            existing.name_custom = true;
                        }
                        existing.alert_enabled = alert_enabled;
                        existing.alert_cooldown_secs = cooldown;
                    } else {
                        config.nodes.push(node);
                    }
                    {
                        let mut s = shared.lock().unwrap();
                        if let Some(info) = s.nodes.iter_mut().find(|n| n.id == id) {
                            info.name = name;
                        }
                        s.config_seq += 1;
                    }
                    let _ = store.save_config(&config);
                }
                UiCommand::SetNodeThreshold(node_id, threshold) => {
                    threshold_overridden.insert(node_id.clone(), ());
                    config.node_mut(&node_id).dry_threshold = threshold;
                    let _ = store.save_config(&config);
                    let mut s = shared.lock().unwrap();
                    s.config_seq += 1;
                }
                UiCommand::ClearHistory(node_id) => {
                    history.remove(&node_id);
                    let _ = store.clear_history(&node_id);
                    let mut s = shared.lock().unwrap();
                    if s.selected_node.as_deref() == Some(node_id.as_str()) {
                        refresh_selected_view(&mut s, &history);
                    }
                    log_event(&mut s, "History cleared.");
                }
            }
        }

        // ---- BLE events ------------------------------------------------------
        while let Ok(ev) = ble_rx.try_recv() {
            handle_ble_event(
                ev,
                &shared,
                &store,
                &mut config,
                &mut history,
                &mut alerts,
                &mut error_gate,
                &mut disconnect_gate,
                &mut threshold_overridden,
                &mut last_history_save,
                &mut was_connected,
            );
        }

        // ---- Prune expired toasts ---------------------------------------------
        {
            let mut s = shared.lock().unwrap();
            let max_age = Duration::from_secs_f32(TOAST_LIFETIME_SECS + 0.75);
            s.toasts.retain(|t| t.created.elapsed() < max_age);
        }

        thread::sleep(Duration::from_millis(30));
    }
}

fn log_event(s: &mut SharedState, msg: impl Into<String>) {
    let msg = msg.into();
    if msg.is_empty() {
        return;
    }
    s.status_message = msg.clone();
    s.log.push_front(msg);
    while s.log.len() > 60 {
        s.log.pop_back();
    }
}

fn set_status(shared: &Arc<Mutex<SharedState>>, msg: &str) {
    let mut s = shared.lock().unwrap();
    log_event(&mut s, msg);
}

fn record_error(shared: &Arc<Mutex<SharedState>>, msg: impl Into<String>) {
    let msg = msg.into();
    let mut s = shared.lock().unwrap();
    s.last_error = msg.clone();
    log_event(&mut s, format!("Error: {msg}"));
}

fn push_toast(s: &mut SharedState, title: &str, body: &str, kind: ToastKind) {
    s.toasts.push_back(Toast {
        title: title.to_string(),
        body: body.to_string(),
        kind,
        created: Instant::now(),
    });
    while s.toasts.len() > 4 {
        s.toasts.pop_front();
    }
}

fn notify(shared: &Arc<Mutex<SharedState>>, title: &str, body: &str, kind: ToastKind) {
    {
        let mut s = shared.lock().unwrap();
        push_toast(&mut s, title, body, kind);
    }
    let _ = show_local_notification(title, body);
}

fn node_name(config: &AppConfig, id: &str) -> String {
    config
        .node(id)
        .map(|n| {
            if n.name.trim().is_empty() {
                id.to_string()
            } else {
                n.name.clone()
            }
        })
        .unwrap_or_else(|| id.to_string())
}

/// Rebuild the selected-node view (reading, chart feed, averages).
fn refresh_selected_view(s: &mut SharedState, history: &HistoryStore) {
    let selected = s.selected_node.clone();
    let Some(id) = selected else {
        s.reading = None;
        s.history.clear();
        s.history_len = 0;
        s.daily_average = None;
        return;
    };
    s.reading = s
        .latest_by_node
        .get(&id)
        .cloned()
        .or_else(|| history.get(&id).last().cloned());
    s.history_len = history.get(&id).len();
    let start = s.history_len.saturating_sub(240);
    s.history = history.get(&id)[start..].to_vec();
    s.daily_average = history.daily_average(&id, now_ms());
}

#[allow(clippy::too_many_arguments)]
fn handle_ble_event(
    ev: BleEvent,
    shared: &Arc<Mutex<SharedState>>,
    store: &LocalStore,
    config: &mut AppConfig,
    history: &mut HistoryStore,
    alerts: &mut AlertMonitor,
    error_gate: &mut CooldownGate,
    disconnect_gate: &mut CooldownGate,
    threshold_overridden: &mut HashMap<String, ()>,
    last_history_save: &mut HashMap<String, Instant>,
    was_connected: &mut bool,
) {
    match ev {
        BleEvent::State(state) => {
            let mut notify_disconnect = false;
            {
                let mut s = shared.lock().unwrap();
                let prev_connected = *was_connected;

                match &state {
                    ConnectionState::Connected => {
                        s.connected_since = Some(Instant::now());
                        s.last_error.clear();
                        log_event(&mut s, "Connected to node.");
                    }
                    ConnectionState::Reconnecting => {
                        log_event(&mut s, "Link lost. Reconnecting...");
                    }
                    ConnectionState::Scanning => {
                        s.scanning = true;
                        log_event(&mut s, "Scanning for SoilSense nodes...");
                    }
                    ConnectionState::Connecting => {
                        log_event(&mut s, "Connecting...");
                    }
                    ConnectionState::Disconnected => {
                        s.scanning = false;
                        let lost = prev_connected;
                        s.connected_since = None;
                        s.active_node = None;
                        s.device_config = None;
                        s.firmware_version = None;
                        if lost {
                            log_event(&mut s, "Connection lost.");
                            let cooldown_ms =
                                (config.prefs.notification_cooldown_secs.saturating_mul(1000)
                                    as i64)
                                    .max(1000);
                            notify_disconnect = config.prefs.notify_disconnect
                                && disconnect_gate.allow("disconnect", cooldown_ms, now_ms());
                        } else {
                            log_event(&mut s, "Disconnected.");
                        }
                    }
                    ConnectionState::Error(e) => {
                        s.scanning = false;
                        s.last_error = e.clone();
                        log_event(&mut s, format!("BLE error: {e}"));
                    }
                }

                *was_connected = matches!(state, ConnectionState::Connected);
                s.connection = state;
            }
            if notify_disconnect {
                notify(
                    shared,
                    "SoilSense",
                    "Node disconnected. Monitoring pauses until the link is back.",
                    ToastKind::Error,
                );
            }
        }
        BleEvent::Devices(list) => {
            let mut s = shared.lock().unwrap();
            merge_discovered(&mut s, config, list, store, history);
        }
        BleEvent::Measurement(m) => {
            let active = shared.lock().unwrap().active_node.clone();
            let Some(node_id) = active else { return };

            // Merge partial notifications (moisture-only / raw-only updates).
            let merged = {
                let mut s = shared.lock().unwrap();
                let prev = s.latest_by_node.get(&node_id).cloned();
                let mut r = m;
                if let Some(prev) = prev {
                    if r.raw_adc == 0 && prev.raw_adc != 0 {
                        r.raw_adc = prev.raw_adc;
                    }
                    if r.status == SensorStatus::Unknown && prev.status != SensorStatus::Unknown {
                        r.status = prev.status;
                        r.valid = prev.valid;
                    }
                }
                r.received_ms = now_ms() as u64;
                r.node_id = Some(node_id.clone());
                s.latest_by_node.insert(node_id.clone(), r.clone());
                if s.selected_node.as_deref() == Some(node_id.as_str()) {
                    s.reading = Some(r.clone());
                    s.last_update = Some(Instant::now());
                    s.reading_seq += 1;
                }
                r
            };

            // History + throttled persistence.
            history.push(&node_id, merged.clone());
            let entry = last_history_save
                .entry(node_id.clone())
                .or_insert_with(Instant::now);
            if entry.elapsed() >= Duration::from_secs(4) {
                *entry = Instant::now();
                let snapshot = history.get(&node_id).to_vec();
                let _ = store.save_history(&node_id, &snapshot);
            }

            // Dry-alert evaluation (per-node threshold + cooldown).
            let node_cfg = config.node(&node_id).cloned().unwrap_or_default();
            let name = node_name(config, &node_id);
            let alerts_on = node_cfg.alert_enabled
                && config.prefs.notifications_enabled
                && config.prefs.notify_dry;
            if let Some(evt) = alerts.evaluate(
                &node_id,
                node_cfg.dry_threshold,
                alerts_on,
                node_cfg.alert_cooldown_secs,
                merged.moisture_percent,
                merged.valid,
                now_ms(),
            ) {
                match evt {
                    AlertEvent::Dry {
                        moisture,
                        threshold,
                    } => {
                        let body =
                            format!("{name} dropped below threshold ({moisture}% < {threshold}%)");
                        notify(
                            shared,
                            "ALERT: Soil Moisture Low",
                            &body,
                            ToastKind::Warning,
                        );
                    }
                    AlertEvent::Recovered { moisture, .. } => {
                        if config.prefs.notify_recovered {
                            let body = format!("{name} moisture recovered to {moisture}%.");
                            notify(shared, "SoilSense", &body, ToastKind::Success);
                        }
                    }
                }
            }

            // Sensor-error notifications (separate cooldown gate).
            if (merged.status.is_error() || !merged.valid)
                && config.prefs.notify_sensor_error
                && error_gate.allow(
                    &format!("err-{node_id}"),
                    (config.prefs.notification_cooldown_secs.saturating_mul(1000) as i64).max(1000),
                    now_ms(),
                )
            {
                let body = if merged.valid {
                    format!("{name}: sensor status {}", merged.status.label())
                } else {
                    format!("{name}: sensor reading invalid — check probe/calibration")
                };
                notify(shared, "SoilSense Sensor", &body, ToastKind::Error);
            }

            // Keep the selected view's counters fresh.
            {
                let mut s = shared.lock().unwrap();
                if s.selected_node.as_deref() == Some(node_id.as_str()) {
                    s.history_len = history.get(&node_id).len();
                    s.daily_average = history.daily_average(&node_id, now_ms());
                }
            }
        }
        BleEvent::Config(cfg) => {
            let active = shared.lock().unwrap().active_node.clone();
            let mut s = shared.lock().unwrap();
            s.device_config = Some(cfg.clone());
            s.config_seq += 1;
            log_event(&mut s, "Configuration synced from node.");
            // Adopt the device's dry threshold unless the user overrode it.
            if let Some(id) = &active {
                if !threshold_overridden.contains_key(id) {
                    config.node_mut(id).dry_threshold = cfg.dry_threshold;
                    let _ = store.save_config(config);
                }
            }
        }
        BleEvent::FirmwareVersion(v) => {
            let mut s = shared.lock().unwrap();
            s.firmware_version = Some(v);
        }
        BleEvent::Info(msg) => {
            if let Some(raw_str) = msg.strip_prefix("RAW:") {
                if let Ok(raw) = raw_str.trim().parse::<u16>() {
                    let mut s = shared.lock().unwrap();
                    if let Some(node_id) = s.active_node.clone() {
                        if let Some(r) = s.latest_by_node.get_mut(&node_id) {
                            r.raw_adc = raw;
                            if s.selected_node.as_deref() == Some(node_id.as_str()) {
                                if let Some(sr) = s.reading.as_mut() {
                                    sr.raw_adc = raw;
                                }
                            }
                        }
                    }
                }
            } else {
                let mut s = shared.lock().unwrap();
                log_event(&mut s, msg);
            }
        }
        BleEvent::Error(msg) => {
            let mut s = shared.lock().unwrap();
            s.last_error = msg.clone();
            log_event(&mut s, format!("Error: {msg}"));
        }
    }
}

fn merge_discovered(
    s: &mut SharedState,
    config: &mut AppConfig,
    list: Vec<DiscoveredDevice>,
    store: &LocalStore,
    history: &mut HistoryStore,
) {
    let ids: Vec<String> = list.iter().map(|d| d.id.clone()).collect();
    let mut added_new = false;
    for d in list {
        config.upsert_discovered(&d.id, &d.name);
        if let Some(info) = s.nodes.iter_mut().find(|n| n.id == d.id) {
            info.rssi = d.rssi;
            info.discovered = true;
            info.known = true;
            if !d.name.trim().is_empty() && !info.name.starts_with("SoilSense (") {
                info.name = d.name.trim().to_string();
            }
        } else {
            s.nodes.push(NodeInfo {
                id: d.id.clone(),
                name: if d.name.trim().is_empty() {
                    d.id.clone()
                } else {
                    d.name.trim().to_string()
                },
                rssi: d.rssi,
                known: true,
                discovered: true,
            });
            added_new = true;
        }
    }
    // Nodes absent from this scan are no longer "discovered" (known nodes stay).
    for info in s.nodes.iter_mut() {
        if !ids.contains(&info.id) {
            info.discovered = false;
        }
    }
    // Sort: active node first, then by RSSI (strongest first).
    let active = s.active_node.clone();
    s.nodes.sort_by(|a, b| {
        let aa = Some(a.id.clone()) == active;
        let bb = Some(b.id.clone()) == active;
        bb.cmp(&aa)
            .then_with(|| b.rssi.unwrap_or(-127).cmp(&a.rssi.unwrap_or(-127)))
    });

    if added_new {
        if config.selected_node.is_none() {
            config.selected_node = s.nodes.first().map(|n| n.id.clone());
            if let Some(id) = &config.selected_node {
                history.ensure_node(id);
                refresh_selected_view(s, history);
            }
        }
        let _ = store.save_config(config);
    }
}
