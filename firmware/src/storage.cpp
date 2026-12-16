#include "storage.h"
#include "soil_math.h"

namespace soilsense {

bool Storage::begin() {
    if (_started) return true;
    _started = _prefs.begin(kNamespace, false);
    return _started;
}

void Storage::end() {
    if (_started) {
        _prefs.end();
        _started = false;
    }
}

static void copyName(char* dest, size_t destSize, const String& src) {
    if (destSize == 0) return;
    size_t n = src.length();
    if (n >= destSize) n = destSize - 1;
    memcpy(dest, src.c_str(), n);
    dest[n] = '\0';
}

DeviceSettings Storage::load() {
    DeviceSettings s;
    if (!_started && !begin()) {
        return s;
    }

    s.dryRaw = static_cast<uint16_t>(_prefs.getUShort("dryRaw", kDefaultDryRaw));
    s.wetRaw = static_cast<uint16_t>(_prefs.getUShort("wetRaw", kDefaultWetRaw));
    s.dryThresholdPercent = static_cast<uint8_t>(_prefs.getUChar("dryThr", kDefaultDryThresholdPercent));
    s.wetRecoveryPercent = static_cast<uint8_t>(_prefs.getUChar("wetThr", kDefaultWetRecoveryPercent));
    const bool hasWetThreshold = _prefs.isKey("wetHi");
    s.wetThresholdPercent = static_cast<uint8_t>(
        _prefs.getUChar("wetHi", kDefaultWetThresholdPercent));
    if (!hasWetThreshold &&
        s.wetRecoveryPercent >= s.wetThresholdPercent &&
        s.wetRecoveryPercent <= kMaxPercent) {
        s.wetThresholdPercent = s.wetRecoveryPercent == kMaxPercent
                                    ? kMaxPercent
                                    : static_cast<uint8_t>(s.wetRecoveryPercent + 1);
        if (_prefs.putUChar("wetHi", s.wetThresholdPercent) > 0) {
            Serial.printf("SETTINGS,source=nvs,result=migrated,wetThreshold=%u\n",
                          static_cast<unsigned int>(s.wetThresholdPercent));
        } else {
            Serial.println("SETTINGS,source=nvs,result=migration_failed");
        }
    }
    s.samplingIntervalMs = _prefs.getULong("sampMs", kDefaultSamplingIntervalMs);
    s.sleepIntervalMs = _prefs.getULong("sleepMs", kDefaultSleepIntervalMs);
    s.adcPin = static_cast<uint8_t>(_prefs.getUChar("adcPin", kDefaultAdcPin));
    s.i2cSdaPin = static_cast<uint8_t>(_prefs.getUChar("sdaPin", kDefaultI2cSdaPin));
    s.i2cSclPin = static_cast<uint8_t>(_prefs.getUChar("sclPin", kDefaultI2cSclPin));
    s.lcdAddress = static_cast<uint8_t>(_prefs.getUChar("lcdAddr", kDefaultLcdAddress));
    s.lcdEnabled = _prefs.getBool("lcdEn", true);
    String name = _prefs.getString("name", "SoilSense");
    copyName(s.deviceName, sizeof(s.deviceName), name);

    String err;
    if (!validate(s, err)) {
        Serial.printf("SETTINGS,source=nvs,result=invalid,reason=%s\n", err.c_str());
        // Fall back to defaults but preserve a safe name.
        DeviceSettings d;
        copyName(d.deviceName, sizeof(d.deviceName), name.length() > 0 ? name : String("SoilSense"));
        return d;
    }
    return s;
}

bool Storage::save(const DeviceSettings& settings) {
    String err;
    if (!validate(settings, err)) {
        Serial.printf("SETTINGS,source=nvs,result=rejected,reason=%s\n", err.c_str());
        return false;
    }
    if (!_started && !begin()) {
        Serial.println("SETTINGS,source=nvs,result=failed,reason=preferences_unavailable");
        return false;
    }

    bool ok = true;
    ok = ok && _prefs.putUShort("dryRaw", settings.dryRaw) > 0;
    ok = ok && _prefs.putUShort("wetRaw", settings.wetRaw) > 0;
    ok = ok && _prefs.putUChar("dryThr", settings.dryThresholdPercent) >= 0;
    ok = ok && _prefs.putUChar("wetThr", settings.wetRecoveryPercent) >= 0;
    ok = ok && _prefs.putUChar("wetHi", settings.wetThresholdPercent) >= 0;
    ok = ok && _prefs.putULong("sampMs", settings.samplingIntervalMs) > 0;
    ok = ok && _prefs.putULong("sleepMs", settings.sleepIntervalMs) >= 0;
    ok = ok && _prefs.putUChar("adcPin", settings.adcPin) >= 0;
    ok = ok && _prefs.putUChar("sdaPin", settings.i2cSdaPin) >= 0;
    ok = ok && _prefs.putUChar("sclPin", settings.i2cSclPin) >= 0;
    ok = ok && _prefs.putUChar("lcdAddr", settings.lcdAddress) >= 0;
    ok = ok && _prefs.putBool("lcdEn", settings.lcdEnabled) >= 0;
    ok = ok && _prefs.putString("name", settings.deviceName) > 0;
    if (!ok) {
        Serial.println("SETTINGS,source=nvs,result=failed,reason=write_failed");
    }
    return ok;
}

bool Storage::resetToDefaults() {
    if (!_started && !begin()) {
        return false;
    }
    bool cleared = _prefs.clear();
    if (!cleared) return false;
    DeviceSettings d;
    return save(d);
}

bool Storage::validate(const DeviceSettings& settings, String& error) {
    if (settings.dryRaw > kAdcMax || settings.wetRaw > kAdcMax) {
        error = "Calibration raw values must be 0-4095";
        return false;
    }
    if (settings.dryRaw == settings.wetRaw) {
        error = "Dry and wet calibration must differ";
        return false;
    }
    const uint16_t diff = settings.dryRaw > settings.wetRaw
                              ? (settings.dryRaw - settings.wetRaw)
                              : (settings.wetRaw - settings.dryRaw);
    if (diff < 100) {
        error = "Dry/wet calibration separation too small";
        return false;
    }
    if (settings.dryThresholdPercent > 100 || settings.wetRecoveryPercent > 100 ||
        settings.wetThresholdPercent > 100) {
        error = "Thresholds must be 0-100";
        return false;
    }
    if (!thresholdsValid(settings.dryThresholdPercent,
                         settings.wetRecoveryPercent,
                         settings.wetThresholdPercent)) {
        error = "Thresholds must satisfy dry < recovery < wet";
        return false;
    }
    if (settings.samplingIntervalMs < kMinSamplingIntervalMs ||
        settings.samplingIntervalMs > kMaxSamplingIntervalMs) {
        error = "Sampling interval out of range";
        return false;
    }
    if (settings.sleepIntervalMs < kMinSleepIntervalMs ||
        settings.sleepIntervalMs > kMaxSleepIntervalMs) {
        error = "Sleep interval out of range";
        return false;
    }
    // Basic pin sanity: ADC pin must be ADC-capable input on ESP32 (GPIO 32-39 typical; 34-39 input-only)
    if (settings.adcPin > 39) {
        error = "ADC pin out of range";
        return false;
    }
    if (settings.i2cSdaPin > 39 || settings.i2cSclPin > 39) {
        error = "I2C pin out of range";
        return false;
    }
    if (settings.lcdAddress < 0x03 || settings.lcdAddress > 0x77) {
        error = "LCD I2C address out of range";
        return false;
    }
    if (settings.deviceName[0] == '\0') {
        error = "Device name cannot be empty";
        return false;
    }
    for (size_t i = 0; i < sizeof(settings.deviceName); ++i) {
        char c = settings.deviceName[i];
        if (c == '\0') break;
        const bool okChar = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
                            (c >= '0' && c <= '9') || c == '-' || c == '_' || c == ' ';
        if (!okChar) {
            error = "Device name contains invalid characters";
            return false;
        }
    }
    error = "";
    return true;
}

} // namespace soilsense
