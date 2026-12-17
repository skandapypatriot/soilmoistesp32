//! Parsed telemetry readings from the ESP32 SoilSense node.
//!
//! Payload formats are defined by the firmware GATT profile v1 (see
//! `docs/ble-protocol.md`): a measurement is a JSON snapshot
//! `{"status","valid","moisturePercent","rawAdc","timestampMs"}` or the
//! individual uint8 / uint16-LE characteristics. This module only parses and
//! stores what the device sends; moisture % is computed by the firmware.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensorStatus {
    Ok,
    Dry,
    Wet,
    Disconnected,
    OutOfRange,
    CalibrationInvalid,
    Unknown,
}

impl SensorStatus {
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "ok" => Self::Ok,
            "dry" => Self::Dry,
            "wet" => Self::Wet,
            "disconnected" => Self::Disconnected,
            "out_of_range" | "outofrange" => Self::OutOfRange,
            "cal_invalid" | "calibrationinvalid" | "calibration_invalid" => {
                Self::CalibrationInvalid
            }
            _ => Self::Unknown,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            SensorStatus::Ok => "OK",
            SensorStatus::Dry => "Dry",
            SensorStatus::Wet => "Wet",
            SensorStatus::Disconnected => "Disconnected",
            SensorStatus::OutOfRange => "Out of range",
            SensorStatus::CalibrationInvalid => "Calibration invalid",
            SensorStatus::Unknown => "Unknown",
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(
            self,
            SensorStatus::Disconnected
                | SensorStatus::OutOfRange
                | SensorStatus::CalibrationInvalid
                | SensorStatus::Unknown
        )
    }
}

/// One parsed telemetry reading.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reading {
    /// Wall-clock time the app received the reading (RFC 3339, local).
    pub timestamp: String,
    /// Epoch milliseconds when the app ingested the reading (0 = unknown).
    /// Used for trend-chart windowing; falls back to parsing `timestamp`.
    #[serde(default)]
    pub received_ms: u64,
    /// Node (device address id) this reading belongs to.
    #[serde(default)]
    pub node_id: Option<String>,
    pub moisture_percent: u8,
    pub raw_adc: u16,
    pub status: SensorStatus,
    pub valid: bool,
}

impl Reading {
    pub fn now(moisture_percent: u8, raw_adc: u16, status: SensorStatus, valid: bool) -> Self {
        Self {
            timestamp: chrono::Local::now().to_rfc3339(),
            received_ms: 0,
            node_id: None,
            moisture_percent,
            raw_adc,
            status,
            valid,
        }
    }

    /// Best-effort epoch-ms for charting: prefer the ingested timestamp,
    /// fall back to parsing the RFC 3339 string.
    pub fn epoch_ms(&self) -> Option<i64> {
        if self.received_ms > 0 {
            return Some(self.received_ms as i64);
        }
        chrono::DateTime::parse_from_rfc3339(&self.timestamp)
            .ok()
            .map(|d| d.timestamp_millis())
    }
}

/// Tolerant parser for the firmware's measurement/status JSON snapshot.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MeasurementSnapshot {
    pub status: String,
    pub valid: bool,
    pub moisture_percent: u8,
    pub raw_adc: u16,
    pub timestamp_ms: u64,
}

impl MeasurementSnapshot {
    pub fn from_json(json: &str) -> Result<Self, String> {
        // Accept the firmware's JSON shape; be tolerant of missing fields.
        let v: serde_json::Value =
            serde_json::from_str(json).map_err(|e| format!("invalid JSON: {e}"))?;
        let status = v
            .get("status")
            .and_then(|x| x.as_str())
            .unwrap_or("unknown")
            .to_string();
        let valid = v.get("valid").and_then(|x| x.as_bool()).unwrap_or(false);
        let moisture_percent = v
            .get("moisturePercent")
            .and_then(|x| x.as_u64())
            .unwrap_or(0)
            .min(100) as u8;
        let raw_adc = v
            .get("rawAdc")
            .and_then(|x| x.as_u64())
            .unwrap_or(0)
            .min(4095) as u16;
        let timestamp_ms = v.get("timestampMs").and_then(|x| x.as_u64()).unwrap_or(0);
        Ok(Self {
            status,
            valid,
            moisture_percent,
            raw_adc,
            timestamp_ms,
        })
    }

    pub fn to_reading(&self) -> Reading {
        Reading::now(
            self.moisture_percent,
            self.raw_adc,
            SensorStatus::from_str(&self.status),
            self.valid,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_snapshot() {
        let s = r#"{"status":"dry","valid":true,"moisturePercent":18,"rawAdc":3000,"timestampMs":12345}"#;
        let snap = MeasurementSnapshot::from_json(s).unwrap();
        assert_eq!(snap.status, "dry");
        assert!(snap.valid);
        assert_eq!(snap.moisture_percent, 18);
        assert_eq!(snap.raw_adc, 3000);
        assert_eq!(snap.timestamp_ms, 12345);
    }

    #[test]
    fn snapshot_tolerates_missing_fields() {
        let snap = MeasurementSnapshot::from_json(r#"{"status":"ok"}"#).unwrap();
        assert_eq!(snap.moisture_percent, 0);
        assert!(!snap.valid);
    }

    #[test]
    fn status_mapping() {
        assert_eq!(
            SensorStatus::from_str("cal_invalid"),
            SensorStatus::CalibrationInvalid
        );
        assert!(SensorStatus::Disconnected.is_error());
        assert!(!SensorStatus::Ok.is_error());
    }

    #[test]
    fn legacy_json_without_new_fields_still_parses() {
        let legacy = r#"{"timestamp":"2026-01-01T12:00:00+00:00","moisture_percent":50,"raw_adc":2000,"status":"ok","valid":true}"#;
        let r: Reading = serde_json::from_str(legacy).unwrap();
        assert_eq!(r.received_ms, 0);
        assert_eq!(r.node_id, None);
        assert!(r.epoch_ms().is_some());
    }
}
