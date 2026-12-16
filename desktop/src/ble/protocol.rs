//! SoilSense BLE GATT protocol v1
//!
//! Service UUID: 7b1f0001-3c6a-4a2b-9d61-6c2f4f000001
//! See docs/ble-protocol.md for the authoritative specification.

pub const SERVICE_UUID: &str = "7b1f0001-3c6a-4a2b-9d61-6c2f4f000001";

pub const CHAR_DEVICE_INFO: &str = "7b1f0002-3c6a-4a2b-9d61-6c2f4f000001";
pub const PROTOCOL_VERSION: &str = "1";
pub const CHAR_FIRMWARE_VERSION: &str = "7b1f0003-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_MOISTURE_PERCENT: &str = "7b1f0004-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_RAW_ADC: &str = "7b1f0005-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_SENSOR_STATUS: &str = "7b1f0006-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_CALIBRATION: &str = "7b1f0007-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_THRESHOLDS: &str = "7b1f0008-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_SAMPLING_INTERVAL: &str = "7b1f0009-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_SLEEP_INTERVAL: &str = "7b1f000a-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_CONFIG: &str = "7b1f000b-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_COMMAND: &str = "7b1f000c-3c6a-4a2b-9d61-6c2f4f000001";
pub const CHAR_MEASUREMENT: &str = "7b1f000d-3c6a-4a2b-9d61-6c2f4f000001";

pub const CMD_PING: &str = "ping";
pub const CMD_REREAD_SENSOR: &str = "reread_sensor";
pub const CMD_SAVE_SETTINGS: &str = "save_settings";
pub const CMD_RESET_DEFAULTS: &str = "reset_defaults";
pub const CMD_SET_DRY_HERE: &str = "set_dry_here";
pub const CMD_SET_WET_HERE: &str = "set_wet_here";
pub const CMD_REBOOT: &str = "reboot";

pub fn is_soilsense_advertisement(name: &str, has_service_uuid: bool) -> bool {
    has_service_uuid || name.to_ascii_lowercase().contains("soilsense")
}

pub fn parse_u8_payload(bytes: &[u8]) -> Result<u8, String> {
    if bytes.len() != 1 {
        return Err(format!("expected 1 byte, got {}", bytes.len()));
    }
    Ok(bytes[0])
}

pub fn parse_u16_le_payload(bytes: &[u8]) -> Result<u16, String> {
    if bytes.len() != 2 {
        return Err(format!("expected 2 bytes, got {}", bytes.len()));
    }
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

pub fn parse_u32_le_payload(bytes: &[u8]) -> Result<u32, String> {
    if bytes.len() != 4 {
        return Err(format!("expected 4 bytes, got {}", bytes.len()));
    }
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub fn encode_u32_le(value: u32) -> Vec<u8> {
    value.to_le_bytes().to_vec()
}

pub fn normalize_uuid(s: &str) -> String {
    s.trim().trim_matches('{').trim_matches('}').to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_u8() {
        assert_eq!(parse_u8_payload(&[42]).unwrap(), 42);
        assert!(parse_u8_payload(&[]).is_err());
    }

    #[test]
    fn parse_u16() {
        assert_eq!(parse_u16_le_payload(&[0x34, 0x12]).unwrap(), 0x1234);
    }

    #[test]
    fn parse_u32() {
        assert_eq!(
            parse_u32_le_payload(&[0x78, 0x56, 0x34, 0x12]).unwrap(),
            0x12345678
        );
        assert_eq!(encode_u32_le(5000), vec![0x88, 0x13, 0x00, 0x00]);
    }

    #[test]
    fn identify_devices_by_service_uuid_or_legacy_name() {
        assert!(is_soilsense_advertisement("Plant Monitor", true));
        assert!(is_soilsense_advertisement("SoilSense ESP32", false));
        assert!(!is_soilsense_advertisement("Plant Monitor", false));
    }
}
