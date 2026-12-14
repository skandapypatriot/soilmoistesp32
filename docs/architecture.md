# SoilSense Architecture

## Overview

SoilSense is a local, USB-powered ESP32 soil moisture monitor with a native Windows desktop app. Communication is direct over BLE (GATT). There is no cloud, no Wi-Fi, and no server.

```
[Capacitive Sensor] --ADC--> [ESP32 Firmware] --BLE GATT--> [Windows Desktop App]
                                 |      |
                                 |      +--> [16x2 I2C LCD]
                                 +--> [NVS/Preferences]
                                                       
[Windows Desktop App] --> local JSON/CSV history (portable, next to exe or AppData)
```

## Firmware (ESP32 / PlatformIO / Arduino C++)

Modules:
- `config.h` - defaults, constants, data structures
- `soil_math.h` - calibration/percent conversion (pure, testable)
- `sensor.*` - ADC sampling, averaging, noise filtering, validation, status classification
- `display.*` - 16x2 HD44780 LCD (I2C) rendering with minimal flicker
- `storage.*` - NVS persistence and settings validation
- `ble_protocol.h` - UUIDs and protocol constants (shared spec mirrored in docs)
- `ble_manager.*` - NimBLE GATT service, characteristics, notifications, command handling
- `main.cpp` - orchestration loop, sampling schedule, auto-save, optional deep sleep

Data flow:
1. `Sensor::read()` averages ADC samples, maps to % using calibration, classifies status.
2. `main` updates BLE characteristics and LCD.
3. BLE notifications are sent on change/connect/reread.
4. Settings writes from BLE are validated, applied in-memory, marked dirty, and persisted to NVS.

## Desktop (Rust / eframe+egui)

Modules:
- `ble/protocol.rs` - UUIDs, payload helpers (mirrors firmware spec)
- `ble/windows_ble.rs` - Windows WinRT BLE backend (scan/connect/GATT read/write/notify)
- `ble/stub.rs` - non-Windows stub (lets non-BLE logic compile/test on Linux)
- `models/` - measurement/config data models + validation + parsing
- `storage/local_store.rs` - portable JSON config/history + CSV export
- `services/notifications.rs` - local notification policy/cooldown; Windows toast on Windows
- `app.rs` - egui UI and application state
- `main.rs` - native Windows entry point

Threading:
- The BLE backend runs on a worker thread and sends `BleEvent`s to the UI via `mpsc`.
- The UI polls events on each frame and repaints periodically.

## Storage

- Device settings: ESP32 NVS (`Preferences` namespace `soilsense`)
- Desktop local data: `soilsense-config.json`, `soilsense-history.json` (portable mode next to exe when writable; fallback `%LOCALAPPDATA%\SoilSense\`)
- Export: CSV (user-chosen path; default next to app data)

## Safety / Robustness

- All settings validated on both firmware and desktop.
- Sensor disconnect/invalid readings surfaced explicitly (no fake readings).
- BLE writes are bounded and parsed defensively.
- History/config load failures fall back to defaults.

## Non-goals

No Wi-Fi, cloud, MQTT, mobile app, web UI, accounts, OTA, or battery management.
