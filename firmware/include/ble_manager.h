#pragma once

#include "config.h"
#include <Arduino.h>
#include <NimBLEDevice.h>

namespace soilsense {

class Storage;
class Sensor;

struct BleCallbacksContext {
    DeviceSettings* settings = nullptr;
    Storage* storage = nullptr;
    Sensor* sensor = nullptr;
    Measurement* latest = nullptr;
    bool* settingsDirty = nullptr;
    bool* commandPending = nullptr;
    String* lastCommand = nullptr;
};

class BleManager {
public:
    BleManager();

    void begin(DeviceSettings& settings,
               Storage& storage,
               Sensor& sensor,
               Measurement& latest,
               bool& settingsDirty,
               bool& commandPending,
               String& lastCommand);

    void update(const Measurement& measurement, const DeviceSettings& settings);
    void notifyMeasurement(const Measurement& measurement);
    bool isConnected() const;
    BleState state() const;
    void setAdvertising(bool enable);

private:
    void setupService();
    void refreshConfigCharacteristics(const DeviceSettings& settings);
    static String makeStatusJson(const Measurement& m);
    static String makeConfigJson(const DeviceSettings& s);

    NimBLEServer* _server = nullptr;
    NimBLEService* _service = nullptr;

    NimBLECharacteristic* _deviceInfoChar = nullptr;
    NimBLECharacteristic* _firmwareChar = nullptr;
    NimBLECharacteristic* _moistureChar = nullptr;
    NimBLECharacteristic* _rawChar = nullptr;
    NimBLECharacteristic* _statusChar = nullptr;
    NimBLECharacteristic* _calibrationChar = nullptr;
    NimBLECharacteristic* _thresholdsChar = nullptr;
    NimBLECharacteristic* _samplingChar = nullptr;
    NimBLECharacteristic* _sleepChar = nullptr;
    NimBLECharacteristic* _configChar = nullptr;
    NimBLECharacteristic* _commandChar = nullptr;
    NimBLECharacteristic* _measurementChar = nullptr; // notify JSON snapshot

    BleCallbacksContext _ctx;
    bool _started = false;
};

} // namespace soilsense
