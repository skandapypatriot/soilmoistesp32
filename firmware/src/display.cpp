#include "display.h"
#include <Wire.h>

namespace soilsense {

Display::Display(DeviceSettings& settings)
    : _settings(&settings),
      _lcd(settings.lcdAddress, kLcdColumns, kLcdRows),
      _enabled(settings.lcdEnabled) {}

void Display::begin() {
    _enabled = _settings->lcdEnabled;
    if (!_enabled) {
        _initialized = false;
        return;
    }
    Wire.begin(_settings->i2cSdaPin, _settings->i2cSclPin);
    _lcd.init();
    _lcd.backlight();
    _lcd.clear();
    _initialized = true;
    _lastLine0 = "";
    _lastLine1 = "";
}

void Display::setEnabled(bool enabled) {
    _enabled = enabled;
    if (!_enabled && _initialized) {
        _lcd.noBacklight();
        _lcd.clear();
        _initialized = false;
    } else if (_enabled && !_initialized) {
        begin();
    }
}

String Display::fit16(const String& text) const {
    String t = text;
    if (t.length() > kLcdColumns) {
        t = t.substring(0, kLcdColumns);
    }
    while (t.length() < kLcdColumns) {
        t += ' ';
    }
    return t;
}

void Display::printLine(uint8_t row, const String& text) {
    String fitted = fit16(text);
    String* last = (row == 0) ? &_lastLine0 : &_lastLine1;
    if (*last == fitted) return;
    _lcd.setCursor(0, row);
    _lcd.print(fitted);
    *last = fitted;
}

void Display::showBoot() {
    if (!_enabled) return;
    if (!_initialized) begin();
    printLine(0, "SoilSense");
    printLine(1, "USB POWERED");
}

void Display::showMessage(const char* line1, const char* line2) {
    if (!_enabled) return;
    if (!_initialized) begin();
    printLine(0, String(line1));
    printLine(1, String(line2));
}

void Display::update(const Measurement& measurement, BleState bleState, bool bleConfigMode) {
    if (!_enabled) return;
    if (!_initialized) begin();

    String line0;
    String line1;

    if (isErrorStatus(measurement.status)) {
        line0 = "Sensor Error!";
        switch (measurement.status) {
            case SensorStatus::Disconnected: line1 = "Check Probe"; break;
            case SensorStatus::OutOfRange:   line1 = "ADC Out Range"; break;
            case SensorStatus::CalibrationInvalid: line1 = "Cal Invalid"; break;
            default: line1 = "Check Sensor"; break;
        }
    } else if (measurement.status == SensorStatus::Dry) {
        line0 = "SOIL TOO DRY!";
        line1 = "Moisture: " + String(measurement.moisturePercent) + "%";
    } else {
        // Normal / wet / ok
        line0 = "Soil: " + String(measurement.moisturePercent) + "% ";
        line0 += (measurement.status == SensorStatus::Wet) ? "WET" : "OK";
        if (bleState == BleState::Connected) {
            line1 = bleConfigMode ? "BLE CFG READY" : "BLE CONNECTED";
        } else if (bleState == BleState::Advertising) {
            line1 = "USB BLE READY";
        } else {
            line1 = "USB POWERED";
        }
    }

    // Ensure fit
    line0 = fit16(line0);
    line1 = fit16(line1);
    printLine(0, line0);
    printLine(1, line1);
}

} // namespace soilsense
