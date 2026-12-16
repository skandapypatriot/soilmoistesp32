#pragma once

#include <stdint.h>

namespace soilsense {

inline bool calibrationValid(uint16_t dryRaw, uint16_t wetRaw) {
    if (dryRaw == wetRaw) return false;
    if (dryRaw > 4095 || wetRaw > 4095) return false;
    const uint16_t diff = dryRaw > wetRaw ? (dryRaw - wetRaw) : (wetRaw - dryRaw);
    return diff >= 100;
}

inline uint8_t rawToPercent(uint16_t raw, uint16_t dryRaw, uint16_t wetRaw) {
    if (!calibrationValid(dryRaw, wetRaw)) {
        return 0;
    }
    int32_t percent = 0;
    if (dryRaw > wetRaw) {
        // Typical capacitive sensor: dryRaw > wetRaw (raw falls as moisture rises)
        percent = static_cast<int32_t>(dryRaw - raw) * 100 /
                  static_cast<int32_t>(dryRaw - wetRaw);
    } else {
        // Reversed orientation
        percent = static_cast<int32_t>(raw - dryRaw) * 100 /
                  static_cast<int32_t>(wetRaw - dryRaw);
    }
    if (percent < 0) percent = 0;
    if (percent > 100) percent = 100;
    return static_cast<uint8_t>(percent);
}

inline bool thresholdsValid(uint8_t dryThreshold,
                            uint8_t recoveryThreshold,
                            uint8_t wetThreshold) {
    return dryThreshold < recoveryThreshold &&
           (recoveryThreshold < wetThreshold ||
            (recoveryThreshold == 100 && wetThreshold == 100)) &&
           wetThreshold <= 100;
}

enum class MoistureBand : uint8_t {
    Ok,
    Dry,
    Wet,
};

inline MoistureBand classifyMoisture(uint8_t percent,
                                     uint8_t dryThreshold,
                                     uint8_t recoveryThreshold,
                                     uint8_t wetThreshold,
                                     bool& dryLatched) {
    if (percent <= dryThreshold) {
        dryLatched = true;
    } else if (dryLatched && percent >= recoveryThreshold) {
        dryLatched = false;
    }

    if (dryLatched) {
        return MoistureBand::Dry;
    }
    return percent >= wetThreshold ? MoistureBand::Wet : MoistureBand::Ok;
}

class RailDisconnectDebouncer {
public:
    explicit RailDisconnectDebouncer(uint8_t consecutiveSamples = 3)
        : _requiredSamples(consecutiveSamples == 0 ? 1 : consecutiveSamples) {}

    bool update(bool railCandidate) {
        if (railCandidate) {
            _goodCount = 0;
            if (_railCount < _requiredSamples) {
                ++_railCount;
            }
            if (_railCount >= _requiredSamples) {
                _disconnected = true;
            }
        } else {
            _railCount = 0;
            if (_goodCount < _requiredSamples) {
                ++_goodCount;
            }
            if (_goodCount >= _requiredSamples) {
                _disconnected = false;
            }
        }
        return _disconnected;
    }

private:
    uint8_t _requiredSamples;
    uint8_t _railCount = 0;
    uint8_t _goodCount = 0;
    bool _disconnected = false;
};

} // namespace soilsense
