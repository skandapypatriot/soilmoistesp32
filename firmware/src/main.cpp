#include <Arduino.h>

#include "config.h"
#include "storage.h"
#include "sensor.h"
#include "display.h"
#include "ble_manager.h"

using namespace soilsense;

static DeviceSettings g_settings;
static Storage g_storage;
static Sensor g_sensor(g_settings);
static Display g_display(g_settings);
static BleManager g_ble;

static Measurement g_latest;
static bool g_settingsDirty = false;
static bool g_commandPending = false;
static String g_lastCommand;
static uint32_t g_lastSampleMs = 0;
static bool g_lastConnected = false;

static void applySettingsSideEffects() {
    g_sensor.updateSettings(g_settings);
    g_display.setEnabled(g_settings.lcdEnabled);
}

static void takeMeasurementAndPublish(bool forceNotify) {
    g_latest = g_sensor.read();
    g_ble.update(g_latest, g_settings);

    const bool connected = g_ble.isConnected();
    g_display.update(g_latest, g_ble.state(), connected);

    // Notify on change or when forced (e.g. command/reread/connect transition).
    static uint8_t lastPercent = 255;
    static uint16_t lastRaw = 0xFFFF;
    static SensorStatus lastStatus = SensorStatus::Ok;
    const bool changed = (g_latest.moisturePercent != lastPercent) ||
                         (g_latest.rawAdc != lastRaw) ||
                         (g_latest.status != lastStatus);

    if (connected && (forceNotify || changed)) {
        g_ble.notifyMeasurement(g_latest);
    }

    lastPercent = g_latest.moisturePercent;
    lastRaw = g_latest.rawAdc;
    lastStatus = g_latest.status;
}

static void handleCommand(const String& cmd) {
    if (cmd == "ping") {
        return;
    } else if (cmd == "reread_sensor") {
        takeMeasurementAndPublish(true);
    } else if (cmd == "save_settings") {
        if (g_storage.save(g_settings)) {
            g_settingsDirty = false;
            g_ble.update(g_latest, g_settings);
        }
    } else if (cmd == "reset_defaults") {
        if (g_storage.resetToDefaults()) {
            g_settings = g_storage.load();
            g_settingsDirty = false;
            applySettingsSideEffects();
            takeMeasurementAndPublish(true);
        }
    } else if (cmd == "set_dry_here") {
        uint16_t raw = g_sensor.lastRaw();
        if (raw == 0) raw = g_sensor.readRawAverage();
        DeviceSettings next = g_settings;
        next.dryRaw = raw;
        String err;
        if (Storage::validate(next, err)) {
            g_settings = next;
            g_settingsDirty = true;
            g_ble.update(g_latest, g_settings);
        }
    } else if (cmd == "set_wet_here") {
        uint16_t raw = g_sensor.lastRaw();
        if (raw == 0) raw = g_sensor.readRawAverage();
        DeviceSettings next = g_settings;
        next.wetRaw = raw;
        String err;
        if (Storage::validate(next, err)) {
            g_settings = next;
            g_settingsDirty = true;
            g_ble.update(g_latest, g_settings);
        }
    } else if (cmd == "reboot") {
        if (g_settingsDirty) {
            g_storage.save(g_settings);
        }
        delay(100);
        ESP.restart();
    }
    // Unknown commands are ignored (no crash).
}

void setup() {
    Serial.begin(115200);
    delay(200);
    Serial.println();
    Serial.println("SoilSense firmware booting...");

    if (!g_storage.begin()) {
        Serial.println("WARN: NVS init failed, using defaults");
    }
    g_settings = g_storage.load();

    g_sensor.begin();
    g_display.begin();
    g_display.showBoot();

    g_ble.begin(g_settings, g_storage, g_sensor, g_latest,
                g_settingsDirty, g_commandPending, g_lastCommand);

    // Initial measurement
    takeMeasurementAndPublish(true);
    g_lastSampleMs = millis();

    Serial.println("SoilSense ready.");
}

void loop() {
    const uint32_t now = millis();
    const bool connected = g_ble.isConnected();

    // Handle connection transition: notify on connect.
    if (connected && !g_lastConnected) {
        g_ble.update(g_latest, g_settings);
        g_ble.notifyMeasurement(g_latest);
        g_display.update(g_latest, g_ble.state(), true);
    }
    if (!connected && g_lastConnected) {
        // Resume advertising is handled by BLE callback; update display.
        g_display.update(g_latest, g_ble.state(), false);
    }
    g_lastConnected = connected;

    // Handle pending commands from BLE writes.
    if (g_commandPending) {
        String cmd = g_lastCommand;
        g_commandPending = false;
        g_lastCommand = "";
        handleCommand(cmd);
    }

    // Periodic sampling.
    if ((now - g_lastSampleMs) >= g_settings.samplingIntervalMs) {
        g_lastSampleMs = now;
        takeMeasurementAndPublish(false);

        // Auto-persist settings if they were changed over BLE and stable for a cycle.
        if (g_settingsDirty) {
            if (g_storage.save(g_settings)) {
                g_settingsDirty = false;
            }
        }
    }

    // Optional auto-sleep (only when not connected and sleepIntervalMs > 0).
    // USB-powered: this is a power-saving option, not a battery feature.
    // Deep sleep ends BLE connectivity; device wakes by timer.
    if (!connected && g_settings.sleepIntervalMs > 0) {
        const uint32_t idleFor = now - g_lastSampleMs;
        // Sleep after we've completed a sample cycle and the sleep interval has elapsed.
        if (idleFor < 50 && g_settings.sleepIntervalMs > 0) {
            // We just sampled; go to sleep for sleepIntervalMs.
            Serial.printf("Entering deep sleep for %lu ms\n", (unsigned long)g_settings.sleepIntervalMs);
            g_display.showMessage("Sleeping...", "Wake on timer");
            delay(100);
            esp_sleep_enable_timer_wakeup((uint64_t)g_settings.sleepIntervalMs * 1000ULL);
            esp_deep_sleep_start();
        }
    }

    delay(20);
}
