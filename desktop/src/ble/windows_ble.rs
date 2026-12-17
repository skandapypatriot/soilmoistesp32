#![allow(dead_code)]
//! Windows BLE backend using WinRT APIs (windows crate).
//!
//! This module runs BLE operations on a dedicated worker thread and communicates
//! with the UI via mpsc channels. It is intentionally pragmatic: scan, connect,
//! read/write/subscribe for the SoilSense GATT profile.

use crate::ble::protocol;
use crate::storage::config::DeviceConfig;
use crate::telemetry::reading::{MeasurementSnapshot, Reading, SensorStatus};

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{GUID, HSTRING};
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
    BluetoothLEScanningMode,
};
use windows::Devices::Bluetooth::BluetoothLEDevice;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue,
    GattCommunicationStatus, GattDeviceService, GattValueChangedEventArgs, GattWriteOption,
};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};

#[derive(Debug, Clone)]
pub struct DiscoveredDevice {
    pub id: String, // bluetooth address as string
    pub name: String,
    pub rssi: Option<i16>,
    pub address: u64,
}

#[derive(Debug, Clone)]
pub enum ConnectionState {
    Disconnected,
    Scanning,
    Connecting,
    Connected,
    /// A previously connected link was lost; the backend is retrying.
    Reconnecting,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum BleEvent {
    State(ConnectionState),
    Devices(Vec<DiscoveredDevice>),
    Measurement(Reading),
    Config(DeviceConfig),
    FirmwareVersion(String),
    Info(String),
    Error(String),
}

enum Command {
    StartScan,
    StopScan,
    Connect(String),
    Disconnect,
    Refresh,
    Send(String),
    WriteConfig(DeviceConfig),
    WriteCalibration(u16, u16),
    WriteThresholds(u8, u8),
    WriteSamplingInterval(u32),
    WriteSleepInterval(u32),
}

/// Initialize COM/WinRT for the calling worker thread (MTA). Safe to call
/// more than once per thread (returns S_FALSE / RPC_E_CHANGED_MODE, both ignored).
pub fn ensure_com_initialized() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
    }
}

pub struct BleBackend {
    cmd_tx: Sender<Command>,
}

struct ConnectedContext {
    device: BluetoothLEDevice,
    service: GattDeviceService,
    chars: HashMap<String, GattCharacteristic>,
}

impl BleBackend {
    pub fn new() -> (Self, Receiver<BleEvent>) {
        let (event_tx, event_rx) = mpsc::channel();
        let (cmd_tx, cmd_rx) = mpsc::channel();

        thread::spawn(move || {
            ensure_com_initialized();
            let mut worker = Worker::new(event_tx);
            worker.run(cmd_rx);
        });

        (Self { cmd_tx }, event_rx)
    }

    pub fn start_scan(&self) {
        let _ = self.cmd_tx.send(Command::StartScan);
    }
    pub fn stop_scan(&self) {
        let _ = self.cmd_tx.send(Command::StopScan);
    }
    pub fn connect(&self, device_id: String) {
        let _ = self.cmd_tx.send(Command::Connect(device_id));
    }
    pub fn disconnect(&self) {
        let _ = self.cmd_tx.send(Command::Disconnect);
    }
    pub fn refresh(&self) {
        let _ = self.cmd_tx.send(Command::Refresh);
    }
    pub fn send_command(&self, cmd: String) {
        let _ = self.cmd_tx.send(Command::Send(cmd));
    }
    pub fn write_config(&self, config: DeviceConfig) {
        let _ = self.cmd_tx.send(Command::WriteConfig(config));
    }
    pub fn write_calibration(&self, dry: u16, wet: u16) {
        let _ = self.cmd_tx.send(Command::WriteCalibration(dry, wet));
    }
    pub fn write_thresholds(&self, dry: u8, wet_recovery: u8) {
        let _ = self
            .cmd_tx
            .send(Command::WriteThresholds(dry, wet_recovery));
    }
    pub fn write_sampling_interval(&self, ms: u32) {
        let _ = self.cmd_tx.send(Command::WriteSamplingInterval(ms));
    }
    pub fn write_sleep_interval(&self, ms: u32) {
        let _ = self.cmd_tx.send(Command::WriteSleepInterval(ms));
    }
}

struct Worker {
    event_tx: Sender<BleEvent>,
    devices: Arc<Mutex<HashMap<u64, DiscoveredDevice>>>,
    watcher: Option<BluetoothLEAdvertisementWatcher>,
    connected: Option<ConnectedContext>,
    scanning: bool,
    // --- connection resilience state ---
    /// User asked to stay connected: retry after unexpected link loss.
    auto_reconnect: bool,
    /// Last address the user connected to (hex BLE address as u64).
    connect_target: Option<u64>,
    /// When a reconnect attempt is due.
    next_retry: Option<Instant>,
    retry_count: u32,
    /// Last periodic link health check.
    last_health_check: Instant,
}

/// Backoff schedule for auto-reconnect attempts (capped at the last entry).
const RETRY_DELAYS: [Duration; 5] = [
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(30),
];

/// Interval between lightweight link health-check reads.
const HEALTH_CHECK_INTERVAL: Duration = Duration::from_secs(10);

impl Worker {
    fn new(event_tx: Sender<BleEvent>) -> Self {
        Self {
            event_tx,
            devices: Arc::new(Mutex::new(HashMap::new())),
            watcher: None,
            connected: None,
            scanning: false,
            auto_reconnect: false,
            connect_target: None,
            next_retry: None,
            retry_count: 0,
            last_health_check: Instant::now(),
        }
    }

    fn emit_state(&self, state: ConnectionState) {
        let _ = self.event_tx.send(BleEvent::State(state));
    }
    fn emit_error(&self, msg: impl Into<String>) {
        let msg = msg.into();
        let _ = self.event_tx.send(BleEvent::Error(msg.clone()));
    }
    fn emit_info(&self, msg: impl Into<String>) {
        let _ = self.event_tx.send(BleEvent::Info(msg.into()));
    }

    fn run(&mut self, cmd_rx: Receiver<Command>) {
        loop {
            match cmd_rx.recv_timeout(Duration::from_millis(250)) {
                Ok(cmd) => self.handle_command(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // Idle tick: drive reconnect backoff + link health checks.
                    self.tick();
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    /// Periodic maintenance: reconnect scheduling and link health checks.
    fn tick(&mut self) {
        // 1) Reconnect backoff.
        if let Some(at) = self.next_retry {
            if Instant::now() >= at {
                self.next_retry = None;
                if let Some(addr) = self.connect_target {
                    self.emit_state(ConnectionState::Connecting);
                    self.attempt_connect(addr, false);
                }
            }
        }

        // 2) Health check: a small GATT read detects out-of-range/powered-off
        //    devices that WinRT does not otherwise report as disconnected.
        if self.connected.is_some()
            && self.next_retry.is_none()
            && self.last_health_check.elapsed() >= HEALTH_CHECK_INTERVAL
        {
            self.last_health_check = Instant::now();
            if self
                .read_char_string(protocol::CHAR_FIRMWARE_VERSION)
                .is_err()
            {
                self.handle_lost_connection();
            }
        }
    }

    /// A previously connected device became unreachable.
    fn handle_lost_connection(&mut self) {
        self.connected = None;
        self.last_health_check = Instant::now();
        if self.auto_reconnect && self.connect_target.is_some() {
            self.schedule_retry();
        } else {
            self.emit_state(ConnectionState::Disconnected);
        }
    }

    fn schedule_retry(&mut self) {
        self.retry_count = self.retry_count.saturating_add(1);
        let idx = (self.retry_count - 1).min(RETRY_DELAYS.len() as u32 - 1) as usize;
        self.next_retry = Some(Instant::now() + RETRY_DELAYS[idx]);
        self.emit_state(ConnectionState::Reconnecting);
        self.emit_info(format!(
            "Connection lost. Reconnecting (attempt {}, retrying in {}s)...",
            self.retry_count,
            RETRY_DELAYS[idx].as_secs()
        ));
    }

    fn handle_command(&mut self, cmd: Command) {
        match cmd {
            Command::StartScan => self.start_scan(),
            Command::StopScan => self.stop_scan(),
            Command::Connect(id) => self.connect(&id),
            Command::Disconnect => self.disconnect(),
            Command::Refresh => self.refresh(),
            Command::Send(c) => self.send_command(&c),
            Command::WriteConfig(cfg) => self.write_config(cfg),
            Command::WriteCalibration(dry, wet) => self.write_calibration(dry, wet),
            Command::WriteThresholds(dry, wet) => self.write_thresholds(dry, wet),
            Command::WriteSamplingInterval(ms) => self.write_sampling_interval(ms),
            Command::WriteSleepInterval(ms) => self.write_sleep_interval(ms),
        }
    }

    fn start_scan(&mut self) {
        if self.scanning {
            return;
        }
        self.disconnect();
        self.devices.lock().unwrap().clear();
        let watcher = match BluetoothLEAdvertisementWatcher::new() {
            Ok(w) => w,
            Err(e) => {
                self.emit_error(format!(
                    "Failed to create BLE watcher: {e}. Ensure Bluetooth is enabled."
                ));
                self.emit_state(ConnectionState::Error("BLE unavailable".into()));
                return;
            }
        };
        if let Err(e) = watcher.SetScanningMode(BluetoothLEScanningMode::Active) {
            self.emit_error(format!("Failed to set scanning mode: {e}"));
        }

        let devices = Arc::clone(&self.devices);
        let event_tx = self.event_tx.clone();
        let handler = TypedEventHandler::new(
            move |_watcher: &Option<BluetoothLEAdvertisementWatcher>,
                  args: &Option<BluetoothLEAdvertisementReceivedEventArgs>| {
                if let Some(args) = args {
                    let addr = args.BluetoothAddress().unwrap_or(0);
                    let rssi = args.RawSignalStrengthInDBm().ok();
                    let name = args
                        .Advertisement()
                        .and_then(|a| a.LocalName())
                        .map(|s| s.to_string())
                        .unwrap_or_default();

                    // Filter to SoilSense devices by name when name is present.
                    // Some advertisements may omit the name; keep them if they were previously seen as SoilSense.
                    let mut map = devices.lock().unwrap();
                    let dominated = {
                        let existing = map.get(&addr);
                        let is_soilsense = name.to_lowercase().contains("soilsense")
                            || existing
                                .map(|d| d.name.to_lowercase().contains("soilsense"))
                                .unwrap_or(false);
                        if !is_soilsense && !name.is_empty() {
                            return Ok(());
                        }
                        // If name is empty and we haven't seen it as SoilSense, skip.
                        if name.is_empty() && existing.is_none() {
                            return Ok(());
                        }
                        let final_name = if name.is_empty() {
                            existing
                                .map(|d| d.name.clone())
                                .unwrap_or_else(|| format!("SoilSense ({:012X})", addr))
                        } else {
                            name
                        };
                        map.insert(
                            addr,
                            DiscoveredDevice {
                                id: format!("{:012X}", addr),
                                name: final_name,
                                rssi,
                                address: addr,
                            },
                        );
                        let mut list: Vec<DiscoveredDevice> = map.values().cloned().collect();
                        list.sort_by_key(|d| std::cmp::Reverse(d.rssi.unwrap_or(-127)));
                        list
                    };
                    let _ = event_tx.send(BleEvent::Devices(dominated));
                }
                Ok(())
            },
        );

        if let Err(e) = watcher.Received(&handler) {
            self.emit_error(format!("Failed to register scan handler: {e}"));
            self.emit_state(ConnectionState::Error("Scan setup failed".into()));
            return;
        }

        match watcher.Start() {
            Ok(_) => {
                self.scanning = true;
                self.watcher = Some(watcher);
                self.emit_state(ConnectionState::Scanning);
                self.emit_info("Scanning for SoilSense devices...");
            }
            Err(e) => {
                self.emit_error(format!("Failed to start BLE scan: {e}. Check that Bluetooth is on and permissions are granted."));
                self.emit_state(ConnectionState::Error("Scan failed".into()));
            }
        }
    }

    fn stop_scan(&mut self) {
        if let Some(w) = self.watcher.take() {
            let _ = w.Stop();
        }
        self.scanning = false;
    }

    fn connect(&mut self, id: &str) {
        let addr = match u64::from_str_radix(id.trim(), 16) {
            Ok(a) => a,
            Err(_) => {
                self.emit_error("Invalid device address.");
                self.emit_state(ConnectionState::Disconnected);
                return;
            }
        };
        // A user-initiated connect opts into auto-reconnect for this target.
        self.auto_reconnect = true;
        self.connect_target = Some(addr);
        self.retry_count = 0;
        self.next_retry = None;
        self.emit_state(ConnectionState::Connecting);
        self.attempt_connect(addr, true);
    }

    /// Full connect sequence for an address. `announce` distinguishes a
    /// user-initiated connect (verbose errors) from a silent reconnect retry.
    fn attempt_connect(&mut self, addr: u64, announce: bool) {
        self.stop_scan();
        match self.do_connect(addr) {
            Ok(reconnected) => {
                self.retry_count = 0;
                self.next_retry = None;
                self.last_health_check = Instant::now();
                self.emit_state(ConnectionState::Connected);
                if reconnected {
                    self.emit_info("Reconnected to SoilSense device.");
                } else {
                    self.emit_info("Connected to SoilSense device.");
                }
                // Subscribe to notifications and do initial read.
                self.subscribe_notifications();
                self.refresh();
            }
            Err(e) => {
                if announce {
                    self.emit_error(e);
                    self.emit_state(ConnectionState::Disconnected);
                } else if self.auto_reconnect && self.connect_target.is_some() {
                    self.schedule_retry();
                } else {
                    self.emit_state(ConnectionState::Disconnected);
                }
            }
        }
    }

    /// Low-level connect + GATT discovery. Returns Ok(true) when this is a
    /// re-establishment of a previously connected target.
    fn do_connect(&mut self, addr: u64) -> Result<bool, String> {
        let reconnected = self.connect_target == Some(addr) && self.retry_count > 0;

        let device = BluetoothLEDevice::FromBluetoothAddressAsync(addr)
            .and_then(|op| op.get())
            .map_err(|e| format!("Failed to connect to device: {e}"))?;

        let service_uuid = guid_from_str(protocol::SERVICE_UUID);
        let services_result = device
            .GetGattServicesForUuidAsync(service_uuid)
            .and_then(|op| op.get())
            .map_err(|e| format!("Failed to discover GATT services: {e}"))?;

        let status = services_result
            .Status()
            .unwrap_or(GattCommunicationStatus::Unreachable);
        if status != GattCommunicationStatus::Success {
            return Err(format!(
                "GATT service discovery failed with status {:?}. Make sure the device is a SoilSense sensor.",
                status
            ));
        }

        let services = services_result
            .Services()
            .map_err(|e| format!("Failed to read services: {e}"))?;

        let service = services
            .GetAt(0)
            .map_err(|_| "SoilSense GATT service not found on device.".to_string())?;

        let chars = self.discover_chars(&service)?;

        let ctx = ConnectedContext {
            device,
            service,
            chars,
        };
        self.connected = Some(ctx);
        Ok(reconnected)
    }

    fn discover_chars(
        &self,
        service: &GattDeviceService,
    ) -> Result<HashMap<String, GattCharacteristic>, String> {
        let result = service
            .GetCharacteristicsAsync()
            .and_then(|op| op.get())
            .map_err(|e| format!("Failed to get characteristics: {e}"))?;
        let status = result
            .Status()
            .unwrap_or(GattCommunicationStatus::Unreachable);
        if status != GattCommunicationStatus::Success {
            return Err(format!("Characteristic discovery failed: {:?}", status));
        }
        let list = result
            .Characteristics()
            .map_err(|e| format!("Failed to read characteristics: {e}"))?;
        let count = list
            .Size()
            .map_err(|e| format!("Failed to read characteristic count: {e}"))?;
        let mut map = HashMap::new();
        for i in 0..count {
            let ch = list
                .GetAt(i)
                .map_err(|e| format!("Failed to read characteristic: {e}"))?;
            let uuid = ch.Uuid().map_err(|e| format!("Failed to read UUID: {e}"))?;
            let uuid_str = guid_to_string(&uuid);
            map.insert(uuid_str, ch);
        }
        Ok(map)
    }

    fn subscribe_notifications(&mut self) {
        let Some(ctx) = &self.connected else {
            return;
        };
        let notify_chars = [
            protocol::CHAR_MEASUREMENT,
            protocol::CHAR_MOISTURE_PERCENT,
            protocol::CHAR_RAW_ADC,
            protocol::CHAR_SENSOR_STATUS,
        ];

        for uuid in notify_chars {
            let Some(ch) = ctx.chars.get(&protocol::normalize_uuid(uuid)) else {
                continue;
            };
            let cccd = GattClientCharacteristicConfigurationDescriptorValue::Notify;
            let status = ch
                .WriteClientCharacteristicConfigurationDescriptorAsync(cccd)
                .and_then(|op| op.get());
            match status {
                Ok(GattCommunicationStatus::Success) => {
                    // Register value changed handler
                    let event_tx = self.event_tx.clone();
                    let uuid_owned = uuid.to_string();
                    let handler = TypedEventHandler::new(
                        move |_sender: &Option<GattCharacteristic>,
                              args: &Option<GattValueChangedEventArgs>| {
                            if let Some(args) = args {
                                if let Ok(value) = args.CharacteristicValue() {
                                    if let Ok(bytes) = read_ibuffer(&value) {
                                        handle_notification(&event_tx, &uuid_owned, &bytes);
                                    }
                                }
                            }
                            Ok(())
                        },
                    );
                    let _ = ch.ValueChanged(&handler);
                }
                Ok(s) => {
                    self.emit_info(format!(
                        "Notification subscribe for {uuid} returned {:?}",
                        s
                    ));
                }
                Err(e) => {
                    self.emit_info(format!("Could not subscribe to {uuid}: {e}"));
                }
            }
        }
    }

    fn disconnect(&mut self) {
        self.stop_scan();
        self.connected = None;
        // A user-initiated disconnect must not trigger auto-reconnect.
        self.auto_reconnect = false;
        self.next_retry = None;
        self.retry_count = 0;
        self.emit_state(ConnectionState::Disconnected);
    }

    fn read_char_string(&self, uuid: &str) -> Result<String, String> {
        let ctx = self.connected.as_ref().ok_or("Not connected")?;
        let ch = ctx
            .chars
            .get(&protocol::normalize_uuid(uuid))
            .ok_or_else(|| format!("Characteristic not found: {uuid}"))?;
        let result = ch
            .ReadValueAsync()
            .and_then(|op| op.get())
            .map_err(|e| format!("Read failed: {e}"))?;
        let status = result
            .Status()
            .unwrap_or(GattCommunicationStatus::Unreachable);
        if status != GattCommunicationStatus::Success {
            return Err(format!("Read status {:?}", status));
        }
        let value = result
            .Value()
            .map_err(|e| format!("Read value failed: {e}"))?;
        let bytes = read_ibuffer(&value).map_err(|e| format!("Buffer read failed: {e}"))?;
        Ok(String::from_utf8_lossy(&bytes).trim().to_string())
    }

    fn read_char_bytes(&self, uuid: &str) -> Result<Vec<u8>, String> {
        let ctx = self.connected.as_ref().ok_or("Not connected")?;
        let ch = ctx
            .chars
            .get(&protocol::normalize_uuid(uuid))
            .ok_or_else(|| format!("Characteristic not found: {uuid}"))?;
        let result = ch
            .ReadValueAsync()
            .and_then(|op| op.get())
            .map_err(|e| format!("Read failed: {e}"))?;
        let status = result
            .Status()
            .unwrap_or(GattCommunicationStatus::Unreachable);
        if status != GattCommunicationStatus::Success {
            return Err(format!("Read status {:?}", status));
        }
        let value = result
            .Value()
            .map_err(|e| format!("Read value failed: {e}"))?;
        read_ibuffer(&value).map_err(|e| format!("Buffer read failed: {e}"))
    }

    fn write_char_bytes(
        &self,
        uuid: &str,
        bytes: &[u8],
        with_response: bool,
    ) -> Result<(), String> {
        let ctx = self.connected.as_ref().ok_or("Not connected")?;
        let ch = ctx
            .chars
            .get(&protocol::normalize_uuid(uuid))
            .ok_or_else(|| format!("Characteristic not found: {uuid}"))?;
        let writer = DataWriter::new().map_err(|e| format!("DataWriter failed: {e}"))?;
        writer
            .WriteBytes(bytes)
            .map_err(|e| format!("WriteBytes failed: {e}"))?;
        let buffer = writer
            .DetachBuffer()
            .map_err(|e| format!("DetachBuffer failed: {e}"))?;
        let option = if with_response {
            GattWriteOption::WriteWithResponse
        } else {
            GattWriteOption::WriteWithoutResponse
        };
        let status = ch
            .WriteValueWithOptionAsync(&buffer, option)
            .and_then(|op| op.get())
            .map_err(|e| format!("Write failed: {e}"))?;
        if status != GattCommunicationStatus::Success {
            return Err(format!("Write status {:?}", status));
        }
        Ok(())
    }

    fn write_char_string(&self, uuid: &str, value: &str) -> Result<(), String> {
        self.write_char_bytes(uuid, value.as_bytes(), true)
    }

    fn refresh(&mut self) {
        if self.connected.is_none() {
            self.emit_error("Not connected to a device.");
            return;
        }
        // Firmware version
        match self.read_char_string(protocol::CHAR_FIRMWARE_VERSION) {
            Ok(v) => {
                let _ = self.event_tx.send(BleEvent::FirmwareVersion(v));
            }
            Err(e) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Error(format!("Firmware version read: {e}")));
            }
        }
        // Config
        match self.read_char_string(protocol::CHAR_CONFIG) {
            Ok(v) => match DeviceConfig::from_device_json(&v) {
                Ok(cfg) => {
                    let _ = self.event_tx.send(BleEvent::Config(cfg));
                }
                Err(e) => {
                    let _ = self
                        .event_tx
                        .send(BleEvent::Error(format!("Config parse: {e}")));
                }
            },
            Err(e) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Error(format!("Config read: {e}")));
            }
        }
        // Measurement snapshot
        match self.read_char_string(protocol::CHAR_MEASUREMENT) {
            Ok(v) => {
                if let Ok(snap) = MeasurementSnapshot::from_json(&v) {
                    let _ = self.event_tx.send(BleEvent::Measurement(snap.to_reading()));
                }
            }
            Err(_) => {
                // Fall back to individual chars
                let moisture = self
                    .read_char_bytes(protocol::CHAR_MOISTURE_PERCENT)
                    .ok()
                    .and_then(|b| protocol::parse_u8_payload(&b).ok());
                let raw = self
                    .read_char_bytes(protocol::CHAR_RAW_ADC)
                    .ok()
                    .and_then(|b| protocol::parse_u16_le_payload(&b).ok());
                let status_json = self.read_char_string(protocol::CHAR_SENSOR_STATUS).ok();
                if let (Some(m), Some(r)) = (moisture, raw) {
                    let status = status_json
                        .as_deref()
                        .and_then(|s| MeasurementSnapshot::from_json(s).ok())
                        .map(|s| SensorStatus::from_str(&s.status))
                        .unwrap_or(SensorStatus::Unknown);
                    let valid = !status.is_error();
                    let _ = self
                        .event_tx
                        .send(BleEvent::Measurement(Reading::now(m, r, status, valid)));
                }
            }
        }
    }

    fn send_command(&self, cmd: &str) {
        match self.write_char_string(protocol::CHAR_COMMAND, cmd) {
            Ok(_) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Info(format!("Command sent: {cmd}")));
            }
            Err(e) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Error(format!("Command failed: {e}")));
            }
        }
    }

    fn write_config(&mut self, config: DeviceConfig) {
        if let Err(e) = config.validate() {
            let _ = self
                .event_tx
                .send(BleEvent::Error(format!("Invalid config: {e}")));
            return;
        }
        let payload = config.to_device_json().to_string();
        match self.write_char_string(protocol::CHAR_CONFIG, &payload) {
            Ok(_) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Info("Configuration sent to device.".into()));
                // Persist on device
                let _ = self.write_char_string(protocol::CHAR_COMMAND, protocol::CMD_SAVE_SETTINGS);
                // Read back
                self.refresh();
            }
            Err(e) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Error(format!("Config write failed: {e}")));
            }
        }
    }

    fn write_calibration(&mut self, dry: u16, wet: u16) {
        let payload = serde_json::json!({"dry": dry, "wet": wet}).to_string();
        match self.write_char_string(protocol::CHAR_CALIBRATION, &payload) {
            Ok(_) => {
                let _ = self.event_tx.send(BleEvent::Info(format!(
                    "Calibration sent (dry={dry}, wet={wet})."
                )));
                let _ = self.write_char_string(protocol::CHAR_COMMAND, protocol::CMD_SAVE_SETTINGS);
                self.refresh();
            }
            Err(e) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Error(format!("Calibration write failed: {e}")));
            }
        }
    }

    fn write_thresholds(&mut self, dry: u8, wet_recovery: u8) {
        let payload =
            serde_json::json!({"dryThreshold": dry, "wetRecovery": wet_recovery}).to_string();
        match self.write_char_string(protocol::CHAR_THRESHOLDS, &payload) {
            Ok(_) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Info("Thresholds sent.".into()));
                let _ = self.write_char_string(protocol::CHAR_COMMAND, protocol::CMD_SAVE_SETTINGS);
                self.refresh();
            }
            Err(e) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Error(format!("Thresholds write failed: {e}")));
            }
        }
    }

    fn write_sampling_interval(&mut self, ms: u32) {
        match self.write_char_bytes(
            protocol::CHAR_SAMPLING_INTERVAL,
            &protocol::encode_u32_le(ms),
            true,
        ) {
            Ok(_) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Info(format!("Sampling interval set to {ms} ms.")));
                let _ = self.write_char_string(protocol::CHAR_COMMAND, protocol::CMD_SAVE_SETTINGS);
            }
            Err(e) => {
                let _ = self.event_tx.send(BleEvent::Error(format!(
                    "Sampling interval write failed: {e}"
                )));
            }
        }
    }

    fn write_sleep_interval(&mut self, ms: u32) {
        match self.write_char_bytes(
            protocol::CHAR_SLEEP_INTERVAL,
            &protocol::encode_u32_le(ms),
            true,
        ) {
            Ok(_) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Info(format!("Sleep interval set to {ms} ms.")));
                let _ = self.write_char_string(protocol::CHAR_COMMAND, protocol::CMD_SAVE_SETTINGS);
            }
            Err(e) => {
                let _ = self
                    .event_tx
                    .send(BleEvent::Error(format!("Sleep interval write failed: {e}")));
            }
        }
    }
}

fn handle_notification(event_tx: &Sender<BleEvent>, uuid: &str, bytes: &[u8]) {
    let uuid = protocol::normalize_uuid(uuid);
    if uuid == protocol::normalize_uuid(protocol::CHAR_MEASUREMENT)
        || uuid == protocol::normalize_uuid(protocol::CHAR_SENSOR_STATUS)
    {
        if let Ok(text) = std::str::from_utf8(bytes) {
            if let Ok(snap) = MeasurementSnapshot::from_json(text) {
                let _ = event_tx.send(BleEvent::Measurement(snap.to_reading()));
            }
        }
    } else if uuid == protocol::normalize_uuid(protocol::CHAR_MOISTURE_PERCENT) {
        if let Ok(v) = protocol::parse_u8_payload(bytes) {
            // Partial update; the engine merges with the last known values.
            let _ = event_tx.send(BleEvent::Measurement(Reading::now(
                v,
                0,
                SensorStatus::Unknown,
                true,
            )));
        }
    } else if uuid == protocol::normalize_uuid(protocol::CHAR_RAW_ADC) {
        if let Ok(v) = protocol::parse_u16_le_payload(bytes) {
            let _ = event_tx.send(BleEvent::Info(format!("RAW:{v}")));
        }
    }
}

fn read_ibuffer(buffer: &windows::Storage::Streams::IBuffer) -> windows::core::Result<Vec<u8>> {
    let len = buffer.Length()?;
    let reader = DataReader::FromBuffer(buffer)?;
    let mut bytes = vec![0u8; len as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

fn guid_from_str(s: &str) -> GUID {
    // Parse "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
    let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let bytes = |start: usize, len: usize| -> u32 {
        u32::from_str_radix(&hex[start..start + len], 16).unwrap_or(0)
    };
    let d1 = bytes(0, 8);
    let d2 = u16::from_str_radix(&hex[8..12], 16).unwrap_or(0);
    let d3 = u16::from_str_radix(&hex[12..16], 16).unwrap_or(0);
    let mut d4 = [0u8; 8];
    for i in 0..8 {
        d4[i] = u8::from_str_radix(&hex[16 + i * 2..16 + i * 2 + 2], 16).unwrap_or(0);
    }
    GUID::from_values(d1, d2, d3, d4)
}

fn guid_to_string(g: &GUID) -> String {
    // Format GUID as canonical lowercase string.
    // Use Debug formatting which is stable in the windows crate and includes braces.
    let s = format!("{:?}", g);
    s.trim_matches(|c| c == '{' || c == '}').to_lowercase()
}
