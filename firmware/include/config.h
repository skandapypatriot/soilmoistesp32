#pragma once

#include <Arduino.h>

namespace soilsense {

static constexpr const char* kFirmwareVersion = SOILSENSE_FIRMWARE_VERSION;
static constexpr const char* kDeviceNamePrefix = "SoilSense";
static constexpr uint8_t kProtocolVersion = 1;

// Hardware defaults (adjust for your wiring; see docs/hardware.md)
static constexpr uint8_t kDefaultAdcPin = 34;      // ADC1_CH6, input-only pin
static constexpr uint8_t kDefaultI2cSdaPin = 21;
static constexpr uint8_t kDefaultI2cSclPin = 22;
static constexpr uint8_t kDefaultLcdAddress = 0x27;
static constexpr uint8_t kLcdColumns = 16;
static constexpr uint8_t kLcdRows = 2;

// Sampling/filtering
static constexpr uint16_t kDefaultSampleCount = 10;
static constexpr uint16_t kSampleDelayMs = 10;
static constexpr uint32_t kDefaultSamplingIntervalMs = 5000;
static constexpr uint32_t kMinSamplingIntervalMs = 1000;
static constexpr uint32_t kMaxSamplingIntervalMs = 3600000; // 1 hour

// Sleep (USB-powered; optional power-saving)
static constexpr uint32_t kDefaultSleepIntervalMs = 0; // 0 = no auto-sleep
static constexpr uint32_t kMinSleepIntervalMs = 0;
static constexpr uint32_t kMaxSleepIntervalMs = 3600000;

// Calibration defaults (typical capacitive sensor on 12-bit ADC)
// Dry in air is usually higher raw value; wet in water lower. Can be reversed.
static constexpr uint16_t kDefaultDryRaw = 3200;
static constexpr uint16_t kDefaultWetRaw = 1400;
static constexpr uint16_t kAdcMin = 0;
static constexpr uint16_t kAdcMax = 4095;

// Thresholds (moisture percent)
static constexpr uint8_t kDefaultDryThresholdPercent = 30;
static constexpr uint8_t kDefaultWetRecoveryPercent = 40;
static constexpr uint8_t kDefaultWetThresholdPercent = 80;
static constexpr uint8_t kMinPercent = 0;
static constexpr uint8_t kMaxPercent = 100;

// Sensor validity heuristics (for disconnected/floating probe detection)
static constexpr uint16_t kSensorDisconnectedLow = 50;    // suspiciously near rail
static constexpr uint16_t kSensorDisconnectedHigh = 4085; // suspiciously near rail
static constexpr uint8_t kSensorStuckSampleCount = 8;     // identical raw readings in window

enum class SensorStatus : uint8_t {
    Ok = 0,
    Dry = 1,
    Wet = 2,
    Disconnected = 3,
    OutOfRange = 4,
    CalibrationInvalid = 5,
};

enum class BleState : uint8_t {
    Disabled = 0,
    Advertising = 1,
    Connected = 2,
};

struct DeviceSettings {
    uint16_t dryRaw = kDefaultDryRaw;
    uint16_t wetRaw = kDefaultWetRaw;
    uint8_t dryThresholdPercent = kDefaultDryThresholdPercent;
    uint8_t wetRecoveryPercent = kDefaultWetRecoveryPercent;
    uint8_t wetThresholdPercent = kDefaultWetThresholdPercent;
    uint32_t samplingIntervalMs = kDefaultSamplingIntervalMs;
    uint32_t sleepIntervalMs = kDefaultSleepIntervalMs;
    uint8_t adcPin = kDefaultAdcPin;
    uint8_t i2cSdaPin = kDefaultI2cSdaPin;
    uint8_t i2cSclPin = kDefaultI2cSclPin;
    uint8_t lcdAddress = kDefaultLcdAddress;
    bool lcdEnabled = true;
    char deviceName[24] = "SoilSense";
};

struct Measurement {
    uint16_t rawAdc = 0;
    uint8_t moisturePercent = 0;
    SensorStatus status = SensorStatus::Ok;
    uint32_t timestampMs = 0;
    bool valid = false;
};

inline const char* sensorStatusToString(SensorStatus status) {
    switch (status) {
        case SensorStatus::Ok: return "ok";
        case SensorStatus::Dry: return "dry";
        case SensorStatus::Wet: return "wet";
        case SensorStatus::Disconnected: return "disconnected";
        case SensorStatus::OutOfRange: return "out_of_range";
        case SensorStatus::CalibrationInvalid: return "cal_invalid";
        default: return "unknown";
    }
}

inline bool isErrorStatus(SensorStatus status) {
    return status == SensorStatus::Disconnected ||
           status == SensorStatus::OutOfRange ||
           status == SensorStatus::CalibrationInvalid;
}

} // namespace soilsense
