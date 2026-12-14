#pragma once

#include "config.h"

namespace soilsense {

class Sensor {
public:
    explicit Sensor(const DeviceSettings& settings);

    void begin();
    Measurement read();
    uint16_t readRawAverage();
    static uint8_t rawToPercent(uint16_t raw, uint16_t dryRaw, uint16_t wetRaw);
    static bool calibrationValid(uint16_t dryRaw, uint16_t wetRaw);
    static SensorStatus classify(uint8_t percent,
                                 uint16_t raw,
                                 uint16_t dryRaw,
                                 uint16_t wetRaw,
                                 bool calibrationOk,
                                 bool disconnected);

    void updateSettings(const DeviceSettings& settings);
    uint16_t lastRaw() const { return _lastRaw; }

private:
    bool detectDisconnected(uint16_t raw);
    const DeviceSettings* _settings;
    uint16_t _lastRaw = 0;
    uint16_t _recentRaw[8] = {0};
    uint8_t _recentIndex = 0;
    uint8_t _recentCount = 0;
};

} // namespace soilsense
