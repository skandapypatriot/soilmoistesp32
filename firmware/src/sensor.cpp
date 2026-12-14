#include "sensor.h"
#include "soil_math.h"

#include <math.h>

namespace soilsense {

Sensor::Sensor(const DeviceSettings& settings) : _settings(&settings) {}

void Sensor::begin() {
    analogReadResolution(12);
    // ADC_11db gives full-scale range close to 0-3.3V on ESP32.
    analogSetPinAttenuation(_settings->adcPin, ADC_11db);
    pinMode(_settings->adcPin, INPUT);
}

void Sensor::updateSettings(const DeviceSettings& settings) {
    _settings = &settings;
    analogSetPinAttenuation(_settings->adcPin, ADC_11db);
    pinMode(_settings->adcPin, INPUT);
}

uint16_t Sensor::readRawAverage() {
    // Discard first sample to reduce mux/settling artifacts.
    (void)analogRead(_settings->adcPin);
    delay(2);

    uint32_t sum = 0;
    const uint16_t count = kDefaultSampleCount;
    for (uint16_t i = 0; i < count; ++i) {
        sum += static_cast<uint32_t>(analogRead(_settings->adcPin));
        delay(kSampleDelayMs);
    }
    const uint16_t avg = static_cast<uint16_t>(sum / count);
    _lastRaw = avg;

    _recentRaw[_recentIndex] = avg;
    _recentIndex = static_cast<uint8_t>((_recentIndex + 1) % kSensorStuckSampleCount);
    if (_recentCount < kSensorStuckSampleCount) {
        _recentCount++;
    }
    return avg;
}

bool Sensor::calibrationValid(uint16_t dryRaw, uint16_t wetRaw) {
    return soilsense::calibrationValid(dryRaw, wetRaw);
}

uint8_t Sensor::rawToPercent(uint16_t raw, uint16_t dryRaw, uint16_t wetRaw) {
    return soilsense::rawToPercent(raw, dryRaw, wetRaw);
}

bool Sensor::detectDisconnected(uint16_t raw) {
    // Rail-stuck heuristic: probes floating/disconnected often peg near 0 or 4095.
    if (raw <= kSensorDisconnectedLow || raw >= kSensorDisconnectedHigh) {
        return true;
    }

    // Stuck-value heuristic: only flag when readings are identical AND sit at an
    // extreme that is unlikely for a real soil measurement. This avoids false
    // positives when a stable sensor genuinely produces the same averaged value.
    if (_recentCount >= kSensorStuckSampleCount) {
        bool allSame = true;
        for (uint8_t i = 1; i < _recentCount; ++i) {
            if (_recentRaw[i] != _recentRaw[0]) {
                allSame = false;
                break;
            }
        }
        if (allSame) {
            const uint16_t v = _recentRaw[0];
            if (v <= 150 || v >= 3950) {
                return true;
            }
            // Otherwise treat as suspicious but not definitive; do not flag as disconnected.
        }
    }
    return false;
}

SensorStatus Sensor::classify(uint8_t percent,
                              uint16_t raw,
                              uint16_t /*dryRaw*/,
                              uint16_t /*wetRaw*/,
                              bool calibrationOk,
                              bool disconnected) {
    if (!calibrationOk) {
        return SensorStatus::CalibrationInvalid;
    }
    if (raw > kAdcMax) {
        return SensorStatus::OutOfRange;
    }
    if (disconnected) {
        return SensorStatus::Disconnected;
    }
    // Threshold classification is applied by caller with hysteresis context;
    // this base classification reports Ok for valid readings.
    (void)percent;
    return SensorStatus::Ok;
}

Measurement Sensor::read() {
    Measurement m;
    m.timestampMs = millis();
    m.rawAdc = readRawAverage();

    const bool calibrationOk = calibrationValid(_settings->dryRaw, _settings->wetRaw);
    const bool disconnected = detectDisconnected(m.rawAdc);

    if (!calibrationOk) {
        m.status = SensorStatus::CalibrationInvalid;
        m.moisturePercent = 0;
        m.valid = false;
        return m;
    }

    m.moisturePercent = rawToPercent(m.rawAdc, _settings->dryRaw, _settings->wetRaw);

    if (disconnected) {
        m.status = SensorStatus::Disconnected;
        m.valid = false;
        // Keep percent as computed for diagnostics, but mark invalid.
        return m;
    }

    if (m.rawAdc > kAdcMax) {
        m.status = SensorStatus::OutOfRange;
        m.valid = false;
        return m;
    }

    // Hysteresis: dry when below dry threshold, wet/recovered when above recovery.
    // Between thresholds keep previous semantic as "ok" (caller may refine); here we map simply.
    if (m.moisturePercent <= _settings->dryThresholdPercent) {
        m.status = SensorStatus::Dry;
    } else if (m.moisturePercent >= _settings->wetRecoveryPercent) {
        m.status = SensorStatus::Wet;
    } else {
        m.status = SensorStatus::Ok;
    }

    m.valid = true;
    return m;
}

} // namespace soilsense
