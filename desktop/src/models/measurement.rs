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
            Self::Ok => "OK",
            Self::Dry => "Dry",
            Self::Wet => "Too wet",
            Self::Disconnected => "Disconnected",
            Self::OutOfRange => "Out of range",
            Self::CalibrationInvalid => "Calibration invalid",
            Self::Unknown => "Unknown",
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(
            self,
            Self::Disconnected | Self::OutOfRange | Self::CalibrationInvalid | Self::Unknown
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Measurement {
    pub timestamp: String,
    pub moisture_percent: u8,
    pub raw_adc: u16,
    pub status: SensorStatus,
    pub valid: bool,
}

impl Measurement {
    pub fn now(moisture_percent: u8, raw_adc: u16, status: SensorStatus, valid: bool) -> Self {
        Self {
            timestamp: chrono::Local::now().to_rfc3339(),
            moisture_percent,
            raw_adc,
            status,
            valid,
        }
    }
}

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
        // Accept the firmware's JSON shape. Be tolerant of missing fields.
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

    #[allow(dead_code)]
    pub fn to_measurement(&self) -> Measurement {
        Measurement::now(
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
    fn status_mapping() {
        assert_eq!(
            SensorStatus::from_str("cal_invalid"),
            SensorStatus::CalibrationInvalid
        );
        assert!(SensorStatus::Disconnected.is_error());
        assert!(!SensorStatus::Ok.is_error());
    }
}
