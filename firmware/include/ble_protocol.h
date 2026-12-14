#pragma once

#include <Arduino.h>

namespace soilsense {
namespace ble {

// SoilSense BLE GATT profile v1
// Service UUID: 7b1f0001-3c6a-4a2b-9d61-6c2f4f000001
static constexpr const char* kServiceUuid          = "7b1f0001-3c6a-4a2b-9d61-6c2f4f000001";

// Characteristics
static constexpr const char* kDeviceInfoUuid       = "7b1f0002-3c6a-4a2b-9d61-6c2f4f000001"; // READ, string
static constexpr const char* kFirmwareVersionUuid   = "7b1f0003-3c6a-4a2b-9d61-6c2f4f000001"; // READ, string
static constexpr const char* kMoisturePercentUuid  = "7b1f0004-3c6a-4a2b-9d61-6c2f4f000001"; // READ/NOTIFY, uint8
static constexpr const char* kRawAdcUuid           = "7b1f0005-3c6a-4a2b-9d61-6c2f4f000001"; // READ/NOTIFY, uint16 LE
static constexpr const char* kSensorStatusUuid     = "7b1f0006-3c6a-4a2b-9d61-6c2f4f000001"; // READ/NOTIFY, UTF-8 JSON
static constexpr const char* kCalibrationUuid       = "7b1f0007-3c6a-4a2b-9d61-6c2f4f000001"; // READ/WRITE, UTF-8 JSON {"dry":u16,"wet":u16}
static constexpr const char* kThresholdsUuid        = "7b1f0008-3c6a-4a2b-9d61-6c2f4f000001"; // READ/WRITE, UTF-8 JSON {"dryThreshold":u8,"wetRecovery":u8}
static constexpr const char* kSamplingIntervalUuid  = "7b1f0009-3c6a-4a2b-9d61-6c2f4f000001"; // READ/WRITE, uint32 LE ms
static constexpr const char* kSleepIntervalUuid     = "7b1f000a-3c6a-4a2b-9d61-6c2f4f000001"; // READ/WRITE, uint32 LE ms (0 disables auto sleep)
static constexpr const char* kConfigUuid            = "7b1f000b-3c6a-4a2b-9d61-6c2f4f000001"; // READ/WRITE, UTF-8 JSON snapshot
static constexpr const char* kCommandUuid           = "7b1f000c-3c6a-4a2b-9d61-6c2f4f000001"; // WRITE, UTF-8 string command
static constexpr const char* kMeasurementUuid       = "7b1f000d-3c6a-4a2b-9d61-6c2f4f000001"; // READ/NOTIFY, UTF-8 JSON measurement snapshot

// Commands (written to Command characteristic)
// "ping"                -> no-op / liveness
// "reread_sensor"       -> force immediate sensor reading
// "save_settings"       -> persist current in-memory settings to NVS
// "reset_defaults"      -> reset settings to defaults and persist
// "set_dry_here"        -> set dry calibration to current raw reading
// "set_wet_here"        -> set wet calibration to current raw reading
// "reboot"              -> restart device (settings should already be saved)

} // namespace ble
} // namespace soilsense
