#pragma once

#include "config.h"
#include "soil_math.h"

namespace soilsense {

class Sensor {
public:
    explicit Sensor(const DeviceSettings& settings);

    void begin();
    Measurement read();
    uint16_t readRawAverage();
    static uint8_t rawToPercent(uint16_t raw, uint16_t dryRaw, uint16_t wetRaw);
    static bool calibrationValid(uint16_t dryRaw, uint16_t wetRaw);

    void updateSettings(const DeviceSettings& settings);
    uint16_t lastRaw() const { return _lastRaw; }
    uint16_t lastMinRaw() const { return _lastMinRaw; }
    uint16_t lastMaxRaw() const { return _lastMaxRaw; }

private:
    bool detectDisconnected(uint16_t raw);
    const DeviceSettings* _settings;
    uint16_t _lastRaw = 0;
    uint16_t _lastMinRaw = 0;
    uint16_t _lastMaxRaw = 0;
    uint16_t _recentRaw[8] = {0};
    uint8_t _recentIndex = 0;
    uint8_t _recentCount = 0;
    bool _dryLatched = false;
    RailDisconnectDebouncer _disconnectDebouncer;
};

} // namespace soilsense
