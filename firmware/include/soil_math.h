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

} // namespace soilsense
