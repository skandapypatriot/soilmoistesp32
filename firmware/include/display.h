#pragma once

#include "config.h"
#include <LiquidCrystal_I2C.h>

namespace soilsense {

class Display {
public:
    explicit Display(DeviceSettings& settings);

    void begin();
    void update(const Measurement& measurement, BleState bleState, bool bleConfigMode);
    void showBoot();
    void showMessage(const char* line1, const char* line2);
    void setEnabled(bool enabled);

private:
    void printLine(uint8_t row, const String& text);
    String fit16(const String& text) const;

    DeviceSettings* _settings;
    LiquidCrystal_I2C _lcd;
    bool _initialized = false;
    bool _enabled = true;
    String _lastLine0;
    String _lastLine1;
};

} // namespace soilsense
