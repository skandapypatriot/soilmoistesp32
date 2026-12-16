//! Background engine thread.
//!
//! The BLE backend runs on its own worker thread; this engine owns that
//! backend, drains BLE events, merges partial measurement notifications,
//! appends history, and fires local notifications. It keeps running when the
//! window is minimized to the taskbar, so monitoring + toasts continue in the
//! background. The UI only reads a shared snapshot and sends commands.

use crate::ble::{BleBackend, BleEvent, ConnectionState, DiscoveredDevice};
use crate::models::measurement::{Measurement, SensorStatus};
use crate::models::settings::{AppPreferences, DeviceConfig};
use crate::services::notifications::{
    show_local_notification, NotificationKind, NotificationManager,
};
use crate::storage::local_store::LocalStore;
use crate::ui::widgets::TOAST_LIFETIME_SECS;

use std::collections::VecDeque;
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

pub struct SharedState {
    pub connection: ConnectionState,
    pub devices: Vec<DiscoveredDevice>,
    pub measurement: Option<Measurement>,
    pub config: DeviceConfig,
    pub firmware_version: String,
    pub status_message: String,
    pub last_error: String,
    pub history: Vec<Measurement>,
    pub last_update: Option<Instant>,
    pub connected_since: Option<Instant>,
    pub toasts: VecDeque<Toast>,
    pub log: VecDeque<String>,
    pub config_seq: u64,
    pub measurement_seq: u64,
}

pub enum UiCommand {
    Scan,
    StopScan,
    Connect(String),
    Disconnect,
    Refresh,
    SendCommand(String),
    WriteConfig(DeviceConfig),
    WriteCalibration(u16, u16),
    UpdatePrefs(AppPreferences),
    ClearHistory,
}

pub struct EngineHandle {
    ui_tx: Sender<UiCommand>,
    pub shared: Arc<Mutex<SharedState>>,
}

impl EngineHandle {
    pub fn start() -> Self {
        let store = LocalStore::new();
        let prefs = store.load_preferences();
        let mut history = store.load_history();
        let max = prefs.max_history_points.max(10);
        if history.len() > max {
            let excess = history.len() - max;
            history.drain(0..excess);
        }

        let shared = Arc::new(Mutex::new(SharedState {
            connection: ConnectionState::Disconnected,
            devices: Vec::new(),
            measurement: None,
            config: DeviceConfig::default(),
            firmware_version: "—".to_string(),
            status_message: "Ready. Scan for a SoilSense device.".to_string(),
            last_error: String::new(),
            history,
            last_update: None,
            connected_since: None,
            toasts: VecDeque::new(),
            log: VecDeque::new(),
            config_seq: 0,
            measurement_seq: 0,
        }));

        let (ui_tx, ui_rx) = mpsc::channel();
        let shared_clone = Arc::clone(&shared);
        thread::Builder::new()
            .name("soilsense-engine".to_string())
            .spawn(move || engine_loop(ui_rx, shared_clone, prefs))
            .expect("failed to spawn engine thread");

        Self { ui_tx, shared }
    }

    pub fn send(&self, cmd: UiCommand) {
        let _ = self.ui_tx.send(cmd);
    }
}

fn engine_loop(
    ui_rx: Receiver<UiCommand>,
    shared: Arc<Mutex<SharedState>>,
    mut prefs: AppPreferences,
) {
    #[cfg(target_os = "windows")]
    crate::ble::ensure_com_initialized();

    let (backend, ble_rx) = BleBackend::new();
    let store = LocalStore::new();
    let mut notifications = NotificationManager::default();
    apply_prefs(&mut notifications, &prefs);
    let mut last_history_save = Instant::now();

    loop {
        // UI commands
        while let Ok(cmd) = ui_rx.try_recv() {
            match cmd {
                UiCommand::Scan => {
                    set_status(&shared, "Scanning for SoilSense devices...");
                    backend.start_scan();
                }
                UiCommand::StopScan => {
                    backend.stop_scan();
                    set_status(&shared, "Scan stopped.");
                }
                UiCommand::Connect(id) => {
                    set_status(&shared, "Connecting...");
                    backend.connect(id);
                }
                UiCommand::Disconnect => {
                    backend.disconnect();
                }
                UiCommand::Refresh => {
                    backend.refresh();
                }
                UiCommand::SendCommand(c) => {
                    backend.send_command(c);
                }
                UiCommand::WriteConfig(cfg) => match cfg.validate() {
                    Ok(_) => {
                        set_status(&shared, "Sending settings to device...");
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
                            set_status(&shared, "Sending calibration to device...");
                            backend.write_calibration(dry, wet);
                        }
                        Err(e) => record_error(&shared, e),
                    }
                }
                UiCommand::UpdatePrefs(p) => {
                    apply_prefs(&mut notifications, &p);
                    prefs = p;
                }
                UiCommand::ClearHistory => {
                    let mut s = shared.lock().unwrap();
                    s.history.clear();
                    log_event(&mut s, "History cleared.");
                    drop(s);
                    let _ = store.save_history(&[]);
                }
            }
        }

        // BLE events
        while let Ok(ev) = ble_rx.try_recv() {
            handle_ble_event(
                ev,
                &shared,
                &store,
                &mut notifications,
                &prefs,
                &mut last_history_save,
            );
        }

        // Prune expired toasts
        {
            let mut s = shared.lock().unwrap();
            let max_age = Duration::from_secs_f32(TOAST_LIFETIME_SECS + 0.75);
            s.toasts.retain(|t| t.created.elapsed() < max_age);
        }

        thread::sleep(Duration::from_millis(30));
    }
}

fn apply_prefs(notifications: &mut NotificationManager, p: &AppPreferences) {
    notifications.enabled = p.notifications_enabled;
    notifications.notify_dry = p.notify_dry;
    notifications.notify_wet = p.notify_wet;
    notifications.notify_recovered = p.notify_recovered;
    notifications.notify_sensor_error = p.notify_sensor_error;
    notifications.notify_disconnect = p.notify_disconnect;
    notifications.set_cooldown_secs(p.notification_cooldown_secs);
}

fn log_event(s: &mut SharedState, msg: impl Into<String>) {
    let msg = msg.into();
    if msg.is_empty() {
        return;
    }
    s.status_message = msg.clone();
    s.log.push_front(msg);
    while s.log.len() > 40 {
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

/// Push an in-app toast and fire a local OS notification.
fn notify(shared: &Arc<Mutex<SharedState>>, title: &str, body: &str, kind: ToastKind) {
    {
        let mut s = shared.lock().unwrap();
        push_toast(&mut s, title, body, kind);
    }
    let _ = show_local_notification(title, body);
}

fn kind_from_notification(kind: NotificationKind) -> ToastKind {
    match kind {
        NotificationKind::Dry => ToastKind::Warning,
        NotificationKind::Wet => ToastKind::Warning,
        NotificationKind::Recovered => ToastKind::Success,
        NotificationKind::SensorError => ToastKind::Error,
        NotificationKind::Disconnected => ToastKind::Error,
    }
}

fn handle_ble_event(
    ev: BleEvent,
    shared: &Arc<Mutex<SharedState>>,
    store: &LocalStore,
    notifications: &mut NotificationManager,
    prefs: &AppPreferences,
    last_history_save: &mut Instant,
) {
    match ev {
        BleEvent::State(state) => {
            let lost_connection = {
                let mut s = shared.lock().unwrap();
                let was_connected = matches!(s.connection, ConnectionState::Connected);
                let now_connected = matches!(state, ConnectionState::Connected);
                let lost = was_connected
                    && matches!(
                        state,
                        ConnectionState::Disconnected | ConnectionState::Error(_)
                    );
                if now_connected && !was_connected {
                    s.connected_since = Some(Instant::now());
                    log_event(&mut s, "Connected to SoilSense device.");
                } else if let ConnectionState::Error(e) = &state {
                    s.connected_since = None;
                    s.last_error = e.clone();
                    log_event(&mut s, format!("BLE error: {e}"));
                } else if matches!(state, ConnectionState::Connecting) {
                    log_event(&mut s, "Connecting...");
                } else if matches!(state, ConnectionState::Scanning) {
                    log_event(&mut s, "Scanning for SoilSense devices...");
                } else if matches!(state, ConnectionState::Disconnected) {
                    s.connected_since = None;
                    if was_connected {
                        log_event(&mut s, "Connection lost.");
                    } else {
                        log_event(&mut s, "Disconnected.");
                    }
                }
                s.connection = state;
                lost
            };
            if lost_connection {
                if let Some((kind, msg)) = notifications.evaluate_disconnect() {
                    notify(shared, "SoilSense", &msg, kind_from_notification(kind));
                }
            }
        }
        BleEvent::Devices(list) => {
            let mut s = shared.lock().unwrap();
            s.devices = list;
        }
        BleEvent::Measurement(m) => {
            let merged = {
                let mut s = shared.lock().unwrap();
                let merged = if let Some(prev) = &s.measurement {
                    let moisture = m.moisture_percent;
                    let raw = if m.raw_adc == 0 && prev.raw_adc != 0 {
                        prev.raw_adc
                    } else {
                        m.raw_adc
                    };
                    let status = if m.status == SensorStatus::Unknown
                        && prev.status != SensorStatus::Unknown
                    {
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
                        timestamp: m.timestamp.clone(),
                        moisture_percent: moisture,
                        raw_adc: raw,
                        status,
                        valid,
                    }
                } else {
                    m
                };
                s.measurement = Some(merged.clone());
                s.measurement_seq += 1;
                s.last_update = Some(Instant::now());
                let max = prefs.max_history_points.max(10);
                s.history.push(merged.clone());
                if s.history.len() > max {
                    let excess = s.history.len() - max;
                    s.history.drain(0..excess);
                }
                merged
            };

            if let Some((kind, msg)) =
                notifications.evaluate_measurement(merged.status, merged.moisture_percent)
            {
                notify(shared, "SoilSense", &msg, kind_from_notification(kind));
            }

            // Throttle history writes to disk (~every 4 s) so 1 s sampling does
            // not hammer the filesystem.
            if last_history_save.elapsed() >= Duration::from_secs(4) {
                *last_history_save = Instant::now();
                let snapshot = shared.lock().unwrap().history.clone();
                let _ = store.save_history(&snapshot);
            }
        }
        BleEvent::Config(cfg) => {
            let mut s = shared.lock().unwrap();
            s.config = cfg;
            s.config_seq += 1;
            log_event(&mut s, "Configuration synced from device.");
        }
        BleEvent::FirmwareVersion(v) => {
            let mut s = shared.lock().unwrap();
            s.firmware_version = v;
        }
        BleEvent::Info(msg) => {
            if let Some(raw_str) = msg.strip_prefix("RAW:") {
                if let Ok(raw) = raw_str.trim().parse::<u16>() {
                    let mut s = shared.lock().unwrap();
                    if let Some(m) = &mut s.measurement {
                        m.raw_adc = raw;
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
            push_toast(&mut s, "SoilSense", &msg, ToastKind::Warning);
        }
    }
}
