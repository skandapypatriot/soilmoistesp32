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

Modules (clean separation of concerns):
- `ble/protocol.rs` - UUIDs, payload helpers (mirrors firmware spec exactly)
- `ble/windows_ble.rs` - Windows WinRT BLE backend (scan/connect/GATT read/write/notify, periodic link health checks, auto-reconnect with backoff)
- `ble/stub.rs` - non-Windows stub (lets non-BLE logic compile/test on Linux)
- `engine.rs` - background engine thread: owns BLE backend, config, histories, alert monitors, cooldown gates; the UI never blocks on BLE or disk
- `telemetry/reading.rs` - tolerant parsing of measurement JSON / u8 / u16-LE payloads
- `telemetry/history.rs` - per-node bounded ring buffers, time-window filtering, daily averages
- `telemetry/alerts.rs` - dry-soil threshold evaluation with recovery hysteresis + per-node cooldowns
- `notifications/mod.rs` - Windows toast rendering + per-key cooldown gate
- `storage/config.rs` - app preferences, per-node config, device config model (BLE JSON)
- `storage/local_store.rs` - portable JSON config/history + legacy migration + CSV export
- `ui/theme.rs`, `ui/widgets.rs` - soft light theme + custom painted widgets (gauge, trend chart, cards, toasts)
- `app.rs` - egui UI layout and interaction
- `main.rs` - native Windows entry point

Threading:
- The BLE backend runs on a worker thread and sends `BleEvent`s via `mpsc`.
- The engine thread drains BLE events + UI commands, updates shared state, persists throttled history, and evaluates alerts.
- The UI thread reads an `Arc<Mutex<SharedState>>` snapshot each frame and sends `UiCommand`s; it repaints continuously only while animations/toasts/reconnects are active, otherwise a 1 s heartbeat.

## Storage

- Device settings: ESP32 NVS (`Preferences` namespace `soilsense`)
- Desktop local data (portable mode next to exe when writable; fallback `%LOCALAPPDATA%\SoilSense\`):
  - `soilsense-config.json` - preferences + known nodes (v2; v1 auto-migrated)
  - `soilsense-history-<nodeId>.json` - per-node measurement history
  - `soilsense-history.json.migrated` - legacy flat history kept aside after migration
- Export: CSV with a `node_id` column (default path next to app data)

## Safety / Robustness

- All settings validated on both firmware and desktop.
- Sensor disconnect/invalid readings surfaced explicitly (no fake readings).
- BLE writes are bounded and parsed defensively.
- History/config load failures fall back to defaults.

## Non-goals

No Wi-Fi, cloud, MQTT, mobile app, web UI, accounts, OTA, or battery management.
