# SoilSense

SoilSense is a local-only, USB-powered ESP32 soil moisture monitoring system with a native Windows desktop companion.

- **Firmware:** ESP32 (C++ / PlatformIO / Arduino) reads a capacitive soil moisture sensor, shows status on a 16x2 I2C LCD, and exposes data/config over a documented BLE GATT profile.
- **Desktop app:** Native Windows Rust app (egui/eframe) connects directly over BLE, shows live telemetry with a soft professional UI, raises dry-soil toast alerts with per-node cooldowns, and keeps local history — all offline.
- **No cloud. No Wi-Fi. No mobile app. No battery subsystem. No installer.**

> Moisture percentage is an empirical calibration based on your sensor and soil — **not a laboratory measurement**. The firmware computes it; the desktop app only displays and stores it.

---

## Table of contents

1. [Features](#features)
2. [Architecture](#architecture)
3. [BLE protocol (v1)](#ble-protocol-v1)
4. [Dry-soil alert system](#dry-soil-alert-system)
5. [Repository structure](#repository-structure)
6. [Hardware requirements & wiring](#hardware-requirements--wiring)
7. [Firmware build & flash](#firmware-build--flash)
8. [Desktop app build & run](#desktop-app-build--run)
9. [Portable executable & data files](#portable-executable--data-files)
10. [Using the app](#using-the-app)
11. [Calibration](#calibration)
12. [Power management](#power-management)
13. [Notifications](#notifications)
14. [CI / GitHub Actions](#ci--github-actions)
15. [Troubleshooting](#troubleshooting)
16. [Limitations](#limitations)

---

## Features

### Firmware (ESP32)

- Capacitive soil moisture sensor ADC reading (averaged + filtered, 12-bit ADC1)
- Configurable dry/wet calibration with reversed-sensor support
- Moisture % computed on-device, clamped to 0–100%
- Sensor error detection (disconnected / out-of-range / invalid calibration heuristics)
- 16x2 HD44780 LCD (I2C backpack) status display
- BLE GATT server: measurement notifications, config read/write, command writes
- Settings persisted in NVS (Preferences)
- Optional deep-sleep power saving when disconnected (BLE unavailable during sleep)

### Windows desktop app (Rust, egui/eframe)

- **Soft, professional light UI** — alabaster/slate background, white cards, muted sage accents, terracotta dry-soil warnings, tabular (monospace) numerals so live values don't jitter
- **Node sidebar** — discovered/saved ESP32 nodes with RSSI bars, live moisture %, and connection state chips (Connected / Reconnecting / In range / Saved)
- **Live telemetry workspace** — semicircular moisture gauge with dry-threshold tick and status label (Optimal / Moderate / Dry Alert), threshold card with band visualization, trend chart with dashed threshold line and 1H/6H/24H/7D windows, and a secondary stat strip (raw ADC, BLE link, sampling, last packet, daily average, watering needed)
- **Bidirectional BLE** — receive measurement notifications; write calibration, thresholds, sampling/sleep intervals, LCD settings, and commands (`ping`, `reread_sensor`, `save_settings`, `reset_defaults`, `set_dry_here`, `set_wet_here`, `reboot`)
- **Connection resilience** — periodic link health checks, automatic reconnect with backoff (2s → 30s), graceful handling of malformed/missing packets
- **Dry-soil toast alerts** — Windows toasts + in-app soft banners with node name, current %, and threshold; per-node enable toggle and configurable cooldown (default 30 min) with recovery hysteresis
- **Background operation** — closing the window minimizes to the taskbar; the engine thread keeps monitoring and can still raise notifications (toggle under Alerts & Preferences)
- **Local history & CSV export** — per-node history persisted next to the exe; export the selected node's readings to CSV
- **Portable single-file `SoilSense.exe`** — no installer, no admin, no runtime downloads, no network access

---

## Architecture

```
┌──────────────────────────── desktop (Rust, Windows) ───────────────────────────┐
│                                                                                │
│  ui/            app.rs + theme + widgets  (egui rendering, input)              │
│    │  reads SharedState snapshot, sends UiCommand                               │
│    ▼                                                                           │
│  engine.rs      background thread: owns BLE backend, config, history,          │
│    │            alert monitors, cooldowns; never blocks the UI                 │
│    ├────────────► ble/   protocol.rs (UUIDs + codecs, from firmware spec)      │
│    │               windows_ble.rs (WinRT scan/connect/notify/write +           │
│    │               health checks + auto-reconnect)  ·  stub.rs (non-Windows)   │
│    ├────────────► telemetry/  reading.rs (JSON/u8/u16 parsing)                 │
│    │               history.rs (per-node ring buffers, windowing, averages)     │
│    │               alerts.rs (dry threshold + hysteresis + cooldown policy)    │
│    ├────────────► notifications/  Windows toast rendering + cooldown gate      │
│    └────────────► storage/  config.rs (prefs + per-node config)                │
│                        local_store.rs (portable files, migration, CSV)         │
└────────────────────────────────────────────────────────────────────────────────┘
                     │  BLE GATT (NimBLE server on ESP32)
                     ▼
        firmware/  ESP32: sensor → calibration → LCD → NVS → GATT
```

Design rules:

- The **UI thread never touches BLE or disk**: it reads an `Arc<Mutex<SharedState>>` snapshot and sends `UiCommand`s to the engine thread.
- The **engine owns all mutable state** (config, histories, alert monitors) and persists changes; the app re-reads config from disk when the engine bumps `config_seq`.
- The **BLE backend runs on its own worker thread** with an mpsc command channel; WinRT async calls never run on the UI thread.
- Malformed packets, missing characteristics, and failed reads are logged and surfaced as status/error text — they never panic or block.

Framework choice: **egui/eframe 0.27** — single-binary Windows `.exe` with no runtime dependencies, immediate-mode rendering that matches the custom soft theme (painted gauge/charts/cards), and a non-Windows stub backend so domain logic stays testable on Linux CI. Slint was considered but adds a heavier toolchain and less control over custom-painted telemetry widgets.

---

## BLE protocol (v1)

Authoritative spec: [docs/ble-protocol.md](docs/ble-protocol.md). Mirrored in `firmware/include/ble_protocol.h` and `desktop/src/ble/protocol.rs`.

- **Service:** `7b1f0001-3c6a-4a2b-9d61-6c2f4f000001`
- **Characteristics** (same base UUID, last nibble varies):

| Char | UUID suffix | Props | Format |
|---|---|---|---|
| Device info | `0002` | READ | UTF-8 string |
| Firmware version | `0003` | READ | UTF-8 string |
| Moisture % | `0004` | READ/NOTIFY | uint8 |
| Raw ADC | `0005` | READ/NOTIFY | uint16 LE |
| Sensor status | `0006` | READ/NOTIFY | JSON snapshot |
| Calibration | `0007` | R/W | JSON `{"dry":u16,"wet":u16}` |
| Thresholds | `0008` | R/W | JSON `{"dryThreshold":u8,"wetRecovery":u8}` |
| Sampling interval | `0009` | R/W | uint32 LE ms |
| Sleep interval | `000a` | R/W | uint32 LE ms (0 = off) |
| Config | `000b` | R/W | JSON snapshot |
| Command | `000c` | WRITE | UTF-8 command string |
| Measurement | `000d` | READ/NOTIFY | JSON snapshot |

- **Measurement JSON:** `{"status":"ok|dry|wet|disconnected|out_of_range|cal_invalid","valid":bool,"moisturePercent":0-100,"rawAdc":0-4095,"timestampMs":uptime_ms}`
- **Commands:** `ping`, `reread_sensor`, `save_settings`, `reset_defaults`, `set_dry_here`, `set_wet_here`, `reboot`
- **Calibration math (firmware `soil_math.h`):** linear dry→wet mapping with reversed-range support, clamped 0–100; valid only when dry/wet differ by ≥100 ADC counts and are ≤4095.

The desktop subscribes to the four NOTIFY characteristics, merges partial notifications (moisture-only / raw-only updates) with the last full snapshot, and falls back to reading individual characteristics if the measurement JSON read fails.

---

## Dry-soil alert system

- Each node has a **local dry threshold** (default 30%, synced from the device unless you override it) and an **alert cooldown** (default 30 min).
- A reading below the threshold fires a **Windows toast** and an in-app soft banner containing the node name, current %, and threshold.
- Repeat alerts while dry respect the cooldown; recovery requires moisture ≥ threshold + 5% (hysteresis) before the node can alert again.
- Invalid readings never trigger alerts. Sensor errors and disconnects use separate cooldown gates.
- All toggles live under **Alerts & Preferences**; per-node toggles under the Thresholds card.

---

## Repository structure

```
SoilSense/
├── .github/workflows/        # CI, security, release workflows
├── firmware/                 # ESP32 PlatformIO project (C++)
│   ├── include/              # config.h, ble_protocol.h, soil_math.h, ...
│   ├── src/                  # main, sensor, display, storage, ble_manager
│   └── platformio.ini
├── desktop/                  # Rust Windows desktop app
│   ├── src/
│   │   ├── main.rs           # entry point + window
│   │   ├── app.rs            # UI layout & interaction
│   │   ├── engine.rs         # background engine thread
│   │   ├── ble/              # protocol + WinRT backend + stub
│   │   ├── telemetry/        # reading parsing, history, alert policy
│   │   ├── notifications/    # Windows toasts + cooldown gate
│   │   ├── storage/          # portable config + per-node history
│   │   └── ui/               # soft theme + custom widgets
│   ├── build.rs
│   └── Cargo.toml
├── docs/                     # architecture, hardware, BLE, power, portable, CI
├── ISSUES.md
├── README.md
├── CONTRIBUTING.md
└── LICENSE
```

---

## Hardware requirements & wiring

- ESP32 dev board (USB-powered)
- Capacitive soil moisture sensor (analog, 3.3V compatible)
- 16x2 HD44780 LCD with I2C backpack (PCF8574-type)
- Jumper wires, USB cable
- Windows 10/11 PC with Bluetooth LE for the desktop app

| Component | Pin | ESP32 | Notes |
|---|---|---:|---|
| Soil sensor VCC | VCC | 3.3V | Use 3.3V for ADC safety |
| Soil sensor GND | GND | GND | |
| Soil sensor AOUT | AOUT | GPIO 34 | ADC1 input-only (configurable) |
| LCD I2C VCC | VCC | 5V/3.3V | Depends on backpack module |
| LCD I2C GND | GND | GND | |
| LCD I2C SDA | SDA | GPIO 21 | Configurable |
| LCD I2C SCL | SCL | GPIO 22 | Configurable |

Default LCD I2C address: **0x27** (common alternative: `0x3F`). See [docs/hardware.md](docs/hardware.md).

## Firmware build & flash

Prerequisites: Python + PlatformIO (`pip install platformio`).

```bash
cd firmware
pio run -e esp32dev                                  # build
pio run -e esp32dev -t upload --upload-port /dev/ttyUSB0   # flash
pio device monitor -b 115200                         # serial monitor
```

Configuration defaults are in `firmware/include/config.h`. The PlatformIO platform is pinned to `espressif32@6.5.0` (Arduino-ESP32 2.x) for NimBLE-Arduino 1.4.x compatibility — see ISSUES.md.

## Desktop app build & run

Prerequisites: Rust stable toolchain. The app uses native Windows BLE (WinRT) APIs.

```powershell
cd desktop
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
cargo build --release
```

Output: `desktop\target\release\soilsense-desktop.exe` (portable, release profile uses `opt-level="z"`, LTO, single codegen unit, stripped).

Cross-platform notes:

- On Linux/macOS the crate still compiles and runs tests using a **stub BLE backend**; real BLE is Windows-only.
- Cross-checking the Windows backend from Linux works for compile/lint: `rustup target add x86_64-pc-windows-gnu && cargo clippy --target x86_64-pc-windows-gnu --all-targets -- -D warnings`.
- The official Windows `.exe` is built and attached by GitHub Actions (`windows-ci.yml`); building natively on Windows is the recommended release path.

## Portable executable & data files

- Single `SoilSense.exe`, no installer, no admin, no runtime downloads, no network access.
- Data files are stored **next to the exe when that folder is writable** (portable mode), otherwise in `%LOCALAPPDATA%\SoilSense\`:
  - `soilsense-config.json` — preferences + known nodes (v2 format; v1 files are migrated automatically)
  - `soilsense-history-<nodeId>.json` — measurement history per node
  - `soilsense-history.json.migrated` — legacy flat history kept aside after migration (never deleted)
- CSV export writes `soilsense-export-<nodeId>-<timestamp>.csv` into the data folder.
- The binary is **unsigned**; Windows SmartScreen may show a warning.

See [docs/portable-app.md](docs/portable-app.md).

## Using the app

1. Flash the firmware and power the ESP32 via USB.
2. Ensure Windows Bluetooth is enabled.
3. Launch `SoilSense.exe`.
4. Click **Scan**; discovered nodes appear in the left sidebar (name, RSSI, state).
5. Select a node and click **Connect**. Live readings stream in via BLE notifications.
6. If the link drops, the app shows **Reconnecting…** and retries automatically with backoff.
7. Use **Sync Now** for an immediate read, **Export CSV** for the selected node's history.
8. Closing the window minimizes to the taskbar (background mode); use **Quit** to exit.

BLE protocol details: [docs/ble-protocol.md](docs/ble-protocol.md).

## Calibration

1. Connect to the device and open **Device Configuration**.
2. Place the probe in dry air (or your chosen dry reference); click **Use current** next to *Dry raw* (or **Set dry here**).
3. Place the probe in water / wet soil up to the sensor's marked line; set *Wet raw* the same way.
4. Click **Apply calibration**, then **Save on node** to persist to NVS (writes also auto-save on the device).

Notes:

- Dry/wet must differ by at least 100 ADC counts and stay within 0–4095.
- Reversed sensor orientation is supported (the firmware detects dry>wet vs dry<wet).
- Calibration is empirical and sensor/soil dependent.

## Power management

- USB-powered only.
- Normal mode: periodic sampling + LCD + BLE notifications.
- Optional deep sleep: when `sleepIntervalMs > 0` and no BLE client is connected, the ESP32 sleeps between cycles.
- **During deep sleep BLE is unavailable**; the desktop app cannot receive data until the device wakes.
- For live desktop monitoring, keep the sleep interval at `0`.

See [docs/power-management.md](docs/power-management.md).

## Notifications

- Generated locally by the desktop app from received BLE data (Windows toast API + in-app banners).
- They work only while the app is running (including minimized/background mode) and receiving data.
- No notifications when: the app is quit, the device is disconnected, Bluetooth is off, or the ESP32 is sleeping.
- Controls: global enable + per-type toggles, session cooldown, per-node dry-alert toggle + cooldown, recovery hysteresis.

## CI / GitHub Actions

- `firmware-ci.yml` — PlatformIO build + artifacts (firmware bundle + binary)
- `windows-ci.yml` — fmt / clippy / tests + Windows release build + portable exe artifact
- `security.yml` — cargo audit + gitleaks secret scan
- `release.yml` — tag/manual release with firmware + exe + SHA256 checksums

See [docs/github-actions.md](docs/github-actions.md).

## Troubleshooting

- **LCD blank:** check wiring, contrast pot on the backpack, I2C address (0x27 vs 0x3F), 5V vs 3.3V.
- **No BLE device found:** ensure the ESP32 is powered, firmware flashed, Windows Bluetooth on, device not in deep sleep.
- **Sensor reads 0%/100% always:** calibrate dry/wet for your sensor; check probe wiring.
- **Sensor error shown:** probe disconnected/floating or calibration invalid.
- **App won't connect / keeps reconnecting:** remove old pairing in Windows Bluetooth settings, ensure the device is advertising and within range, retry.
- **No dry alerts:** check the node's alert toggle, the global notification enable, Windows notification permissions, and the cooldown window.
- **No notifications at all:** check app notification settings and Windows notification permissions.

## Limitations

- Single active BLE connection at a time (the WinRT backend manages one link; multiple nodes can be *known/saved* but only one streams live).
- No physical hardware validation was performed in this environment (see ISSUES.md).
- Windows BLE behavior depends on adapter/driver quality.
- Deep sleep prevents live BLE monitoring.
- Sensor accuracy depends on calibration and probe placement.
- The Windows executable is unsigned.
- Background mode is a minimized window — no system tray icon, no auto-start on login, no Windows service.

See [ISSUES.md](ISSUES.md) for the full tracked-limitations list.