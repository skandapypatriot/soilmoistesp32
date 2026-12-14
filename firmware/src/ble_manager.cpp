#include "ble_manager.h"
#include "ble_protocol.h"
#include "storage.h"
#include "sensor.h"

#include <cstring>

namespace soilsense {

namespace {

class ServerCallbacks : public NimBLEServerCallbacks {
public:
    explicit ServerCallbacks(BleManager* mgr) : _mgr(mgr) {}
    void onConnect(NimBLEServer* /*pServer*/) override {
        // Keep advertising stopped while connected (single-client simple model).
    }
    void onDisconnect(NimBLEServer* /*pServer*/) override {
        // Resume advertising so desktop app can reconnect.
        NimBLEDevice::startAdvertising();
    }
private:
    BleManager* _mgr;
};

static bool readJsonUint16(const String& body, const char* key, uint16_t& out) {
    String needle = String("\"") + key + "\":";
    int idx = body.indexOf(needle);
    if (idx < 0) return false;
    idx += needle.length();
    // skip spaces
    while (idx < (int)body.length() && body[idx] == ' ') idx++;
    int end = idx;
    while (end < (int)body.length() && isDigit(body[end])) end++;
    if (end == idx) return false;
    out = static_cast<uint16_t>(body.substring(idx, end).toInt());
    return true;
}

static bool readJsonUint8(const String& body, const char* key, uint8_t& out) {
    uint16_t tmp = 0;
    if (!readJsonUint16(body, key, tmp)) return false;
    if (tmp > 255) return false;
    out = static_cast<uint8_t>(tmp);
    return true;
}

static bool readJsonUint32(const String& body, const char* key, uint32_t& out) {
    String needle = String("\"") + key + "\":";
    int idx = body.indexOf(needle);
    if (idx < 0) return false;
    idx += needle.length();
    while (idx < (int)body.length() && body[idx] == ' ') idx++;
    int end = idx;
    while (end < (int)body.length() && isDigit(body[end])) end++;
    if (end == idx) return false;
    out = static_cast<uint32_t>(strtoul(body.substring(idx, end).c_str(), nullptr, 10));
    return true;
}

static bool readJsonBool(const String& body, const char* key, bool& out) {
    String needle = String("\"") + key + "\":";
    int idx = body.indexOf(needle);
    if (idx < 0) return false;
    idx += needle.length();
    while (idx < (int)body.length() && body[idx] == ' ') idx++;
    if (body.startsWith("true", idx)) { out = true; return true; }
    if (body.startsWith("false", idx)) { out = false; return true; }
    return false;
}

static bool readJsonString(const String& body, const char* key, String& out) {
    String needle = String("\"") + key + "\":\"";
    int idx = body.indexOf(needle);
    if (idx < 0) return false;
    idx += needle.length();
    int end = body.indexOf('"', idx);
    if (end < 0) return false;
    out = body.substring(idx, end);
    return true;
}

class CalibrationCallbacks : public NimBLECharacteristicCallbacks {
public:
    explicit CalibrationCallbacks(BleCallbacksContext* ctx) : _ctx(ctx) {}
    void onWrite(NimBLECharacteristic* c) override {
        String v = c->getValue();
        uint16_t dry = _ctx->settings->dryRaw;
        uint16_t wet = _ctx->settings->wetRaw;
        bool gotDry = readJsonUint16(v, "dry", dry);
        bool gotWet = readJsonUint16(v, "wet", wet);
        if (!gotDry || !gotWet) return;
        DeviceSettings next = *_ctx->settings;
        next.dryRaw = dry;
        next.wetRaw = wet;
        String err;
        if (!Storage::validate(next, err)) return;
        *_ctx->settings = next;
        *_ctx->settingsDirty = true;
    }
private:
    BleCallbacksContext* _ctx;
};

class ThresholdsCallbacks : public NimBLECharacteristicCallbacks {
public:
    explicit ThresholdsCallbacks(BleCallbacksContext* ctx) : _ctx(ctx) {}
    void onWrite(NimBLECharacteristic* c) override {
        String v = c->getValue();
        uint8_t dryT = _ctx->settings->dryThresholdPercent;
        uint8_t wetT = _ctx->settings->wetRecoveryPercent;
        if (!readJsonUint8(v, "dryThreshold", dryT)) return;
        if (!readJsonUint8(v, "wetRecovery", wetT)) return;
        DeviceSettings next = *_ctx->settings;
        next.dryThresholdPercent = dryT;
        next.wetRecoveryPercent = wetT;
        String err;
        if (!Storage::validate(next, err)) return;
        *_ctx->settings = next;
        *_ctx->settingsDirty = true;
    }
private:
    BleCallbacksContext* _ctx;
};

class SamplingCallbacks : public NimBLECharacteristicCallbacks {
public:
    explicit SamplingCallbacks(BleCallbacksContext* ctx) : _ctx(ctx) {}
    void onWrite(NimBLECharacteristic* c) override {
        std::string v = c->getValue();
        if (v.size() == sizeof(uint32_t)) {
            uint32_t ms = 0;
            memcpy(&ms, v.data(), sizeof(uint32_t));
            DeviceSettings next = *_ctx->settings;
            next.samplingIntervalMs = ms;
            String err;
            if (!Storage::validate(next, err)) return;
            *_ctx->settings = next;
            *_ctx->settingsDirty = true;
            return;
        }
        // Also accept JSON {"samplingIntervalMs":N}
        String s = String(v.c_str());
        uint32_t ms = 0;
        if (readJsonUint32(s, "samplingIntervalMs", ms)) {
            DeviceSettings next = *_ctx->settings;
            next.samplingIntervalMs = ms;
            String err;
            if (!Storage::validate(next, err)) return;
            *_ctx->settings = next;
            *_ctx->settingsDirty = true;
        }
    }
private:
    BleCallbacksContext* _ctx;
};

class SleepCallbacks : public NimBLECharacteristicCallbacks {
public:
    explicit SleepCallbacks(BleCallbacksContext* ctx) : _ctx(ctx) {}
    void onWrite(NimBLECharacteristic* c) override {
        std::string v = c->getValue();
        if (v.size() == sizeof(uint32_t)) {
            uint32_t ms = 0;
            memcpy(&ms, v.data(), sizeof(uint32_t));
            DeviceSettings next = *_ctx->settings;
            next.sleepIntervalMs = ms;
            String err;
            if (!Storage::validate(next, err)) return;
            *_ctx->settings = next;
            *_ctx->settingsDirty = true;
            return;
        }
        String s = String(v.c_str());
        uint32_t ms = 0;
        if (readJsonUint32(s, "sleepIntervalMs", ms)) {
            DeviceSettings next = *_ctx->settings;
            next.sleepIntervalMs = ms;
            String err;
            if (!Storage::validate(next, err)) return;
            *_ctx->settings = next;
            *_ctx->settingsDirty = true;
        }
    }
private:
    BleCallbacksContext* _ctx;
};

class ConfigCallbacks : public NimBLECharacteristicCallbacks {
public:
    explicit ConfigCallbacks(BleCallbacksContext* ctx) : _ctx(ctx) {}
    void onWrite(NimBLECharacteristic* c) override {
        String v = c->getValue();
        DeviceSettings next = *_ctx->settings;
        uint16_t u16 = 0;
        uint8_t u8 = 0;
        uint32_t u32 = 0;
        bool b = false;
        String name;
        if (readJsonUint16(v, "dry", u16)) next.dryRaw = u16;
        if (readJsonUint16(v, "wet", u16)) next.wetRaw = u16;
        if (readJsonUint8(v, "dryThreshold", u8)) next.dryThresholdPercent = u8;
        if (readJsonUint8(v, "wetRecovery", u8)) next.wetRecoveryPercent = u8;
        if (readJsonUint32(v, "samplingIntervalMs", u32)) next.samplingIntervalMs = u32;
        if (readJsonUint32(v, "sleepIntervalMs", u32)) next.sleepIntervalMs = u32;
        if (readJsonBool(v, "lcdEnabled", b)) next.lcdEnabled = b;
        if (readJsonString(v, "name", name) && name.length() > 0 && name.length() < sizeof(next.deviceName)) {
            memset(next.deviceName, 0, sizeof(next.deviceName));
            strncpy(next.deviceName, name.c_str(), sizeof(next.deviceName) - 1);
        }
        // LCD address as hex or decimal in JSON number field "lcdAddress"
        if (readJsonUint16(v, "lcdAddress", u16) && u16 <= 0x7F) next.lcdAddress = static_cast<uint8_t>(u16);

        String err;
        if (!Storage::validate(next, err)) return;
        *_ctx->settings = next;
        *_ctx->settingsDirty = true;
    }
private:
    BleCallbacksContext* _ctx;
};

class CommandCallbacks : public NimBLECharacteristicCallbacks {
public:
    explicit CommandCallbacks(BleCallbacksContext* ctx) : _ctx(ctx) {}
    void onWrite(NimBLECharacteristic* c) override {
        String cmd = c->getValue();
        cmd.trim();
        cmd.toLowerCase();
        if (cmd.length() == 0) return;
        *_ctx->lastCommand = cmd;
        *_ctx->commandPending = true;
    }
private:
    BleCallbacksContext* _ctx;
};

} // namespace

BleManager::BleManager() {}

void BleManager::begin(DeviceSettings& settings,
                       Storage& storage,
                       Sensor& sensor,
                       Measurement& latest,
                       bool& settingsDirty,
                       bool& commandPending,
                       String& lastCommand) {
    _ctx.settings = &settings;
    _ctx.storage = &storage;
    _ctx.sensor = &sensor;
    _ctx.latest = &latest;
    _ctx.settingsDirty = &settingsDirty;
    _ctx.commandPending = &commandPending;
    _ctx.lastCommand = &lastCommand;

    NimBLEDevice::init(settings.deviceName);
    NimBLEDevice::setPower(ESP_PWR_LVL_P9);

    _server = NimBLEDevice::createServer();
    _server->setCallbacks(new ServerCallbacks(this));

    setupService();

    NimBLEAdvertising* adv = NimBLEDevice::getAdvertising();
    adv->addServiceUUID(ble::kServiceUuid);
    adv->setScanResponse(true);
    adv->setMinPreferred(0x06);
    adv->setMaxPreferred(0x12);
    NimBLEDevice::startAdvertising();
    _started = true;
}

void BleManager::setupService() {
    _service = _server->createService(ble::kServiceUuid);

    _deviceInfoChar = _service->createCharacteristic(ble::kDeviceInfoUuid, NIMBLE_PROPERTY::READ);
    _deviceInfoChar->setValue(String("SoilSense ESP32"));

    _firmwareChar = _service->createCharacteristic(ble::kFirmwareVersionUuid, NIMBLE_PROPERTY::READ);
    _firmwareChar->setValue(String(kFirmwareVersion));

    _moistureChar = _service->createCharacteristic(ble::kMoisturePercentUuid,
                                                  NIMBLE_PROPERTY::READ | NIMBLE_PROPERTY::NOTIFY);
    uint8_t m = 0;
    _moistureChar->setValue(&m, 1);

    _rawChar = _service->createCharacteristic(ble::kRawAdcUuid,
                                             NIMBLE_PROPERTY::READ | NIMBLE_PROPERTY::NOTIFY);
    uint16_t raw = 0;
    _rawChar->setValue((uint8_t*)&raw, 2);

    _statusChar = _service->createCharacteristic(ble::kSensorStatusUuid,
                                                NIMBLE_PROPERTY::READ | NIMBLE_PROPERTY::NOTIFY);
    _statusChar->setValue(String("{\"status\":\"booting\"}"));

    _calibrationChar = _service->createCharacteristic(ble::kCalibrationUuid,
                                                     NIMBLE_PROPERTY::READ | NIMBLE_PROPERTY::WRITE);
    _calibrationChar->setCallbacks(new CalibrationCallbacks(&_ctx));

    _thresholdsChar = _service->createCharacteristic(ble::kThresholdsUuid,
                                                    NIMBLE_PROPERTY::READ | NIMBLE_PROPERTY::WRITE);
    _thresholdsChar->setCallbacks(new ThresholdsCallbacks(&_ctx));

    _samplingChar = _service->createCharacteristic(ble::kSamplingIntervalUuid,
                                                  NIMBLE_PROPERTY::READ | NIMBLE_PROPERTY::WRITE);
    _samplingChar->setCallbacks(new SamplingCallbacks(&_ctx));

    _sleepChar = _service->createCharacteristic(ble::kSleepIntervalUuid,
                                               NIMBLE_PROPERTY::READ | NIMBLE_PROPERTY::WRITE);
    _sleepChar->setCallbacks(new SleepCallbacks(&_ctx));

    _configChar = _service->createCharacteristic(ble::kConfigUuid,
                                                NIMBLE_PROPERTY::READ | NIMBLE_PROPERTY::WRITE);
    _configChar->setCallbacks(new ConfigCallbacks(&_ctx));

    _commandChar = _service->createCharacteristic(ble::kCommandUuid, NIMBLE_PROPERTY::WRITE);
    _commandChar->setCallbacks(new CommandCallbacks(&_ctx));

    _measurementChar = _service->createCharacteristic(ble::kMeasurementUuid,
                                                     NIMBLE_PROPERTY::READ | NIMBLE_PROPERTY::NOTIFY);
    _measurementChar->setValue(String("{}"));

    _service->start();
    refreshConfigCharacteristics(*_ctx.settings);
}

String BleManager::makeStatusJson(const Measurement& m) {
    String s = "{";
    s += "\"status\":\"" + String(sensorStatusToString(m.status)) + "\",";
    s += "\"valid\":" + String(m.valid ? "true" : "false") + ",";
    s += "\"moisturePercent\":" + String(m.moisturePercent) + ",";
    s += "\"rawAdc\":" + String(m.rawAdc) + ",";
    s += "\"timestampMs\":" + String(m.timestampMs);
    s += "}";
    return s;
}

String BleManager::makeConfigJson(const DeviceSettings& s) {
    String j = "{";
    j += "\"dry\":" + String(s.dryRaw) + ",";
    j += "\"wet\":" + String(s.wetRaw) + ",";
    j += "\"dryThreshold\":" + String(s.dryThresholdPercent) + ",";
    j += "\"wetRecovery\":" + String(s.wetRecoveryPercent) + ",";
    j += "\"samplingIntervalMs\":" + String(s.samplingIntervalMs) + ",";
    j += "\"sleepIntervalMs\":" + String(s.sleepIntervalMs) + ",";
    j += "\"lcdEnabled\":" + String(s.lcdEnabled ? "true" : "false") + ",";
    j += "\"lcdAddress\":" + String(s.lcdAddress) + ",";
    j += "\"name\":\"" + String(s.deviceName) + "\"";
    j += "}";
    return j;
}

void BleManager::refreshConfigCharacteristics(const DeviceSettings& settings) {
    if (!_started) return;

    String cal = "{\"dry\":" + String(settings.dryRaw) + ",\"wet\":" + String(settings.wetRaw) + "}";
    _calibrationChar->setValue(cal);

    String thr = "{\"dryThreshold\":" + String(settings.dryThresholdPercent) +
                 ",\"wetRecovery\":" + String(settings.wetRecoveryPercent) + "}";
    _thresholdsChar->setValue(thr);

    uint32_t samp = settings.samplingIntervalMs;
    _samplingChar->setValue((uint8_t*)&samp, sizeof(uint32_t));

    uint32_t sleepMs = settings.sleepIntervalMs;
    _sleepChar->setValue((uint8_t*)&sleepMs, sizeof(uint32_t));

    _configChar->setValue(makeConfigJson(settings));
}

void BleManager::update(const Measurement& measurement, const DeviceSettings& settings) {
    if (!_started) return;

    uint8_t m = measurement.moisturePercent;
    _moistureChar->setValue(&m, 1);

    uint16_t raw = measurement.rawAdc;
    _rawChar->setValue((uint8_t*)&raw, 2);

    _statusChar->setValue(makeStatusJson(measurement));
    _measurementChar->setValue(makeStatusJson(measurement));
    refreshConfigCharacteristics(settings);
}

void BleManager::notifyMeasurement(const Measurement& measurement) {
    if (!_started) return;
    if (!isConnected()) return;

    uint8_t m = measurement.moisturePercent;
    _moistureChar->setValue(&m, 1);
    _moistureChar->notify();

    uint16_t raw = measurement.rawAdc;
    _rawChar->setValue((uint8_t*)&raw, 2);
    _rawChar->notify();

    String status = makeStatusJson(measurement);
    _statusChar->setValue(status);
    _statusChar->notify();

    _measurementChar->setValue(status);
    _measurementChar->notify();
}

bool BleManager::isConnected() const {
    return _server != nullptr && _server->getConnectedCount() > 0;
}

BleState BleManager::state() const {
    if (!_started) return BleState::Disabled;
    return isConnected() ? BleState::Connected : BleState::Advertising;
}

void BleManager::setAdvertising(bool enable) {
    if (!_started) return;
    if (enable) {
        NimBLEDevice::startAdvertising();
    } else {
        NimBLEDevice::stopAdvertising();
    }
}

} // namespace soilsense
