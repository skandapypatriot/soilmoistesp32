//! App configuration persisted next to the executable (portable mode):
//! global preferences, known sensor nodes, and the device config model
//! exchanged with the ESP32 over BLE.

use serde::{Deserialize, Serialize};

// ---- Device config (BLE JSON model) ---------------------------------------

/// Config snapshot exchanged with the firmware `Config` characteristic
/// (`{"dry","wet","dryThreshold","wetRecovery","samplingIntervalMs",
/// "sleepIntervalMs","lcdEnabled","lcdAddress","name"}`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceConfig {
    pub dry: u16,
    pub wet: u16,
    pub dry_threshold: u8,
    pub wet_recovery: u8,
    pub sampling_interval_ms: u32,
    pub sleep_interval_ms: u32,
    pub lcd_enabled: bool,
    pub lcd_address: u8,
    pub name: String,
}

impl Default for DeviceConfig {
    fn default() -> Self {
        Self {
            dry: 3200,
            wet: 1400,
            dry_threshold: 30,
            wet_recovery: 40,
            sampling_interval_ms: 5000,
            sleep_interval_ms: 0,
            lcd_enabled: true,
            lcd_address: 0x27,
            name: "SoilSense".to_string(),
        }
    }
}

impl DeviceConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.dry > 4095 || self.wet > 4095 {
            return Err("Calibration raw values must be between 0 and 4095.".into());
        }
        if self.dry == self.wet {
            return Err("Dry and wet calibration values must be different.".into());
        }
        let diff = self.dry.abs_diff(self.wet);
        if diff < 100 {
            return Err("Dry/wet calibration separation must be at least 100 ADC counts.".into());
        }
        if self.dry_threshold >= self.wet_recovery {
            return Err("Dry threshold must be lower than wet recovery threshold.".into());
        }
        if self.sampling_interval_ms < 1000 || self.sampling_interval_ms > 3_600_000 {
            return Err("Sampling interval must be between 1000 ms and 3600000 ms.".into());
        }
        if self.sleep_interval_ms > 3_600_000 {
            return Err("Sleep interval must be between 0 and 3600000 ms.".into());
        }
        if self.name.trim().is_empty() || self.name.len() > 23 {
            return Err("Device name must be 1-23 characters.".into());
        }
        Ok(())
    }

    pub fn to_device_json(&self) -> serde_json::Value {
        serde_json::json!({
            "dry": self.dry,
            "wet": self.wet,
            "dryThreshold": self.dry_threshold,
            "wetRecovery": self.wet_recovery,
            "samplingIntervalMs": self.sampling_interval_ms,
            "sleepIntervalMs": self.sleep_interval_ms,
            "lcdEnabled": self.lcd_enabled,
            "lcdAddress": self.lcd_address,
            "name": self.name,
        })
    }

    pub fn from_device_json(json: &str) -> Result<Self, String> {
        let v: serde_json::Value =
            serde_json::from_str(json).map_err(|e| format!("invalid config JSON: {e}"))?;
        let mut cfg = Self::default();
        if let Some(x) = v.get("dry").and_then(|x| x.as_u64()) {
            cfg.dry = x.min(4095) as u16;
        }
        if let Some(x) = v.get("wet").and_then(|x| x.as_u64()) {
            cfg.wet = x.min(4095) as u16;
        }
        if let Some(x) = v.get("dryThreshold").and_then(|x| x.as_u64()) {
            cfg.dry_threshold = x.min(100) as u8;
        }
        if let Some(x) = v.get("wetRecovery").and_then(|x| x.as_u64()) {
            cfg.wet_recovery = x.min(100) as u8;
        }
        if let Some(x) = v.get("samplingIntervalMs").and_then(|x| x.as_u64()) {
            cfg.sampling_interval_ms = x.min(u32::MAX as u64) as u32;
        }
        if let Some(x) = v.get("sleepIntervalMs").and_then(|x| x.as_u64()) {
            cfg.sleep_interval_ms = x.min(u32::MAX as u64) as u32;
        }
        if let Some(x) = v.get("lcdEnabled").and_then(|x| x.as_bool()) {
            cfg.lcd_enabled = x;
        }
        if let Some(x) = v.get("lcdAddress").and_then(|x| x.as_u64()) {
            cfg.lcd_address = (x & 0x7F) as u8;
        }
        if let Some(x) = v.get("name").and_then(|x| x.as_str()) {
            cfg.name = x.to_string();
        }
        cfg.validate()?;
        Ok(cfg)
    }
}

// ---- App preferences --------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppPreferences {
    pub notifications_enabled: bool,
    pub notify_dry: bool,
    pub notify_recovered: bool,
    pub notify_sensor_error: bool,
    pub notify_disconnect: bool,
    /// Global cooldown for non-dry session notifications (sensor errors,
    /// disconnects). Dry alerts use each node's own cooldown.
    pub notification_cooldown_secs: u64,
    pub max_history_points: usize,
    /// When true, closing the window minimizes the app to the taskbar instead
    /// of exiting, so BLE monitoring + local notifications keep running.
    pub background_on_close: bool,
    /// Default dry threshold applied to newly discovered nodes.
    pub default_dry_threshold: u8,
    /// Default per-node alert cooldown (seconds) for newly discovered nodes.
    pub default_alert_cooldown_secs: u64,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            notifications_enabled: true,
            notify_dry: true,
            notify_recovered: true,
            notify_sensor_error: true,
            notify_disconnect: true,
            notification_cooldown_secs: 300,
            max_history_points: 2000,
            background_on_close: true,
            default_dry_threshold: 30,
            default_alert_cooldown_secs: 1800,
        }
    }
}

// ---- Per-node configuration -------------------------------------------------

/// Local (app-side) configuration for one known sensor node. The node id is
/// the BLE address rendered as a 12-digit hex string.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NodeConfig {
    pub id: String,
    pub name: String,
    /// True once the user has given the node a custom label; the app then
    /// stops overwriting it with the advertised BLE name.
    pub name_custom: bool,
    pub dry_threshold: u8,
    pub alert_enabled: bool,
    pub alert_cooldown_secs: u64,
}

impl NodeConfig {
    pub fn new(id: impl Into<String>, name: impl Into<String>, prefs: &AppPreferences) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            name_custom: false,
            dry_threshold: prefs.default_dry_threshold.min(100),
            alert_enabled: prefs.notifications_enabled && prefs.notify_dry,
            alert_cooldown_secs: prefs.default_alert_cooldown_secs,
        }
    }
}

impl Default for NodeConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            name_custom: false,
            dry_threshold: 30,
            alert_enabled: true,
            alert_cooldown_secs: 1800,
        }
    }
}

// ---- App config (portable file) ----------------------------------------------

/// Version 2 config: preferences + known nodes + last selection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub version: u32,
    #[serde(default)]
    pub prefs: AppPreferences,
    #[serde(default)]
    pub nodes: Vec<NodeConfig>,
    #[serde(default)]
    pub selected_node: Option<String>,
}

impl AppConfig {
    pub fn new() -> Self {
        Self {
            version: 2,
            prefs: AppPreferences::default(),
            nodes: Vec::new(),
            selected_node: None,
        }
    }

    /// Look up (or insert with defaults) the config for a node id.
    pub fn node_mut(&mut self, id: &str) -> &mut NodeConfig {
        if !self.nodes.iter().any(|n| n.id == id) {
            let cfg = NodeConfig::new(id, format!("SoilSense ({id})"), &self.prefs);
            self.nodes.push(cfg);
        }
        // Ensure the last entry exists and return it.
        self.nodes.last_mut().expect("node inserted above")
    }

    pub fn node(&self, id: &str) -> Option<&NodeConfig> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn upsert_discovered(&mut self, id: &str, name: &str) {
        if let Some(node) = self.nodes.iter_mut().find(|n| n.id == id) {
            // Keep the user's custom label; otherwise adopt the latest
            // advertised name.
            if !node.name_custom && !name.trim().is_empty() {
                node.name = name.trim().to_string();
            }
        } else {
            self.nodes.push(NodeConfig::new(
                id,
                if name.trim().is_empty() {
                    format!("SoilSense ({id})")
                } else {
                    name.trim().to_string()
                },
                &self.prefs,
            ));
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_valid() {
        assert!(DeviceConfig::default().validate().is_ok());
    }

    #[test]
    fn invalid_thresholds() {
        let c = DeviceConfig {
            dry_threshold: 50,
            wet_recovery: 40,
            ..Default::default()
        };
        assert!(c.validate().is_err());
    }

    #[test]
    fn parse_device_json() {
        let j = r#"{"dry":3100,"wet":1500,"dryThreshold":25,"wetRecovery":35,"samplingIntervalMs":10000,"sleepIntervalMs":0,"lcdEnabled":true,"lcdAddress":39,"name":"Plant1"}"#;
        let c = DeviceConfig::from_device_json(j).unwrap();
        assert_eq!(c.dry, 3100);
        assert_eq!(c.wet, 1500);
        assert_eq!(c.lcd_address, 39);
        assert_eq!(c.name, "Plant1");
    }

    #[test]
    fn legacy_preferences_default_background_on() {
        let p: AppPreferences = serde_json::from_str(r#"{"notifications_enabled":false}"#).unwrap();
        assert!(!p.notifications_enabled);
        assert!(p.background_on_close);
        assert_eq!(p.default_dry_threshold, 30);
    }

    #[test]
    fn app_config_roundtrip_with_defaults() {
        let mut cfg = AppConfig::new();
        cfg.upsert_discovered("AABBCCDDEEFF", "Greenhouse 1");
        assert_eq!(cfg.nodes.len(), 1);
        assert_eq!(cfg.nodes[0].dry_threshold, 30);
        let json = serde_json::to_string(&cfg).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.nodes.len(), 1);
        assert_eq!(back.nodes[0].name, "Greenhouse 1");
    }

    #[test]
    fn discovered_name_updates_but_not_custom() {
        let mut cfg = AppConfig::new();
        cfg.upsert_discovered("AA", "SoilSense");
        cfg.nodes[0].name = "My Node".to_string();
        cfg.nodes[0].name_custom = true;
        cfg.upsert_discovered("AA", "SoilSense");
        assert_eq!(cfg.nodes[0].name, "My Node");

        let mut cfg2 = AppConfig::new();
        cfg2.upsert_discovered("BB", "SoilSense");
        cfg2.upsert_discovered("BB", "Tomato Bed");
        assert_eq!(cfg2.nodes[0].name, "Tomato Bed");
    }
}
