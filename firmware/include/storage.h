#pragma once

#include "config.h"
#include <Preferences.h>

namespace soilsense {

class Storage {
public:
    bool begin();
    void end();

    DeviceSettings load();
    bool save(const DeviceSettings& settings);
    bool resetToDefaults();

    static bool validate(const DeviceSettings& settings, String& error);

private:
    Preferences _prefs;
    bool _started = false;
    static constexpr const char* kNamespace = "soilsense";
};

} // namespace soilsense
