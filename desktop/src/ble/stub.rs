//! Non-Windows stub for the BLE backend.
#![allow(dead_code)]
//!
//! The SoilSense desktop app is a Windows-native BLE client. This stub exists so
//! the project structure compiles on non-Windows hosts for basic checks (fmt/clippy/tests
//! of platform-independent code). Real BLE functionality is only available on Windows.

use crate::models::measurement::Measurement;
use crate::models::settings::DeviceConfig;
use std::sync::mpsc::{self, Receiver, Sender};

#[derive(Debug, Clone)]
pub struct DiscoveredDevice {
    pub id: String,
    pub name: String,
    pub rssi: Option<i16>,
}

#[derive(Debug, Clone)]
pub enum ConnectionState {
    Disconnected,
    Scanning,
    Connecting,
    Connected,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum BleEvent {
    State(ConnectionState),
    Devices(Vec<DiscoveredDevice>),
    Measurement(Measurement),
    Config(DeviceConfig),
    FirmwareVersion(String),
    Info(String),
    Error(String),
}

pub struct BleBackend {
    tx: Sender<BleEvent>,
}

impl BleBackend {
    pub fn new() -> (Self, Receiver<BleEvent>) {
        let (tx, rx) = mpsc::channel();
        (Self { tx }, rx)
    }

    fn unsupported(&self, action: &str) {
        let _ = self.tx.send(BleEvent::Error(format!(
            "{action} is only supported on Windows with Bluetooth LE hardware. This build is a non-Windows stub."
        )));
        let _ = self.tx.send(BleEvent::State(ConnectionState::Disconnected));
    }

    pub fn start_scan(&self) {
        let _ = self.tx.send(BleEvent::State(ConnectionState::Scanning));
        self.unsupported("BLE scanning");
    }

    pub fn stop_scan(&self) {
        let _ = self.tx.send(BleEvent::State(ConnectionState::Disconnected));
    }

    pub fn connect(&self, _device_id: String) {
        let _ = self.tx.send(BleEvent::State(ConnectionState::Connecting));
        self.unsupported("BLE connect");
    }

    pub fn disconnect(&self) {
        let _ = self.tx.send(BleEvent::State(ConnectionState::Disconnected));
    }

    pub fn refresh(&self) {
        self.unsupported("Read");
    }

    pub fn send_command(&self, _cmd: String) {
        self.unsupported("Commands");
    }

    pub fn write_config(&self, _config: DeviceConfig) {
        self.unsupported("Config write");
    }

    pub fn write_calibration(&self, _dry: u16, _wet: u16) {
        self.unsupported("Calibration write");
    }

    pub fn write_thresholds(&self, _dry: u8, _wet_recovery: u8) {
        self.unsupported("Threshold write");
    }

    pub fn write_sampling_interval(&self, _ms: u32) {
        self.unsupported("Sampling interval write");
    }

    pub fn write_sleep_interval(&self, _ms: u32) {
        self.unsupported("Sleep interval write");
    }
}
