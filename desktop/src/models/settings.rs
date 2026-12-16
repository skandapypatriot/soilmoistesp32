use serde::{Deserialize, Serialize};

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

    #[allow(dead_code)]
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

    #[allow(dead_code)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppPreferences {
    pub notifications_enabled: bool,
    pub notify_dry: bool,
    pub notify_recovered: bool,
    pub notify_sensor_error: bool,
    pub notify_disconnect: bool,
    pub notification_cooldown_secs: u64,
    pub max_history_points: usize,
    /// When true, closing the window minimizes the app to the taskbar instead
    /// of exiting, so BLE monitoring + local notifications keep running.
    pub background_on_close: bool,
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
            max_history_points: 500,
            background_on_close: true,
        }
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
    }
}
