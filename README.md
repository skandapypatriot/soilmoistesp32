# SoilSense

SoilSense is a simple, local-only, USB-powered ESP32 soil moisture monitoring system.

- **Firmware:** ESP32 (C++ / PlatformIO / Arduino) reads a capacitive soil moisture sensor, shows status on a 16x2 I2C LCD, and exposes data/config over BLE.
- **Desktop app:** Native Windows Rust app connects directly over BLE to display live readings, calibrate the sensor, adjust settings, and keep local history.
- **No cloud. No Wi-Fi. No mobile app. No battery subsystem.**

> Moisture percentage is an empirical calibration based on your sensor and soil — **not a laboratory measurement**.

## Features

### Firmware (ESP32)
- Capacitive soil moisture sensor ADC reading (averaged, filtered)
- Configurable dry/wet calibration with reversed-range support
- Moisture % clamped to 0-100%
- Sensor error detection (disconnected/out-of-range/invalid calibration heuristics)
- 16x2 HD44780 LCD (I2C backpack) status display
- BLE GATT server for readings, calibration, thresholds, intervals, and commands
- Settings persisted in NVS (Preferences)
- Optional deep-sleep power saving when disconnected (USB-powered; BLE unavailable during sleep)

### Windows desktop app (Rust)
- Native Windows BLE scan/connect/disconnect
- Animated gradient UI: aurora background, glass cards, gradient gauge + trend chart, and animated slide-in toasts
- Live dashboard: moisture %, raw ADC, status, timestamp, firmware version
- Calibration UI (read current raw, set dry/wet, validate, apply, read back)
- Settings UI (thresholds, sampling interval, sleep interval, LCD enabled)
- Local Windows notifications (dry, recovered, sensor error, disconnect) with cooldown
- Background operation: closing the window minimizes to the taskbar while the engine keeps monitoring and can still raise notifications (toggle in Settings)
- Local measurement history + CSV export
- Portable single-file `SoilSense.exe` (no installer, no admin)

## Repository structure

```
SoilSense/
├── .github/workflows/        # CI, security, release workflows
├── firmware/                 # ESP32 PlatformIO project (C++)
│   ├── include/
│   ├── src/
│   └── platformio.ini
├── desktop/                  # Rust Windows desktop app
│   ├── src/
│   │   ├── ble/              # BLE protocol + Windows backend + stub
│   │   ├── models/
│   │   ├── services/
│   │   ├── storage/
│   │   └── ui/ (app.rs)
│   └── Cargo.toml
├── docs/                     # Architecture, hardware, BLE, power, portable app, CI
├── ISSUES.md
├── README.md
├── CONTRIBUTING.md
└── LICENSE
```

## Hardware requirements

- ESP32 dev board (USB-powered)
- Capacitive soil moisture sensor (analog, 3.3V compatible)
- 16x2 HD44780 LCD with I2C backpack (PCF8574-type)
- Jumper wires, USB cable
- Windows 10/11 PC with Bluetooth LE for the desktop app

## Wiring (defaults)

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

## Firmware build instructions

Prerequisites: Python + PlatformIO (`pip install platformio`).

```bash
cd firmware
pio run -e esp32dev
```

Upload (adjust port):

```bash
pio run -e esp32dev -t upload --upload-port /dev/ttyUSB0
```

Serial monitor:

```bash
pio device monitor -b 115200
```

Configuration defaults are in `firmware/include/config.h`.

## Windows application build instructions

Prerequisites: Rust stable toolchain (Windows). The app uses native Windows BLE APIs.

```powershell
cd desktop
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
cargo build --release
```

Output: `desktop\target\release\soilsense-desktop.exe` (portable).

The app can also be compiled for Windows on a Windows runner via GitHub Actions (see below). Cross-compiling the WinRT BLE backend from Linux is not the default path for this project.

## Portable executable behavior

- Single `SoilSense.exe`, no installer, no admin.
- Stores `soilsense-config.json` and `soilsense-history.json` next to the exe when writable.
- Falls back to `%LOCALAPPDATA%\SoilSense\` if the exe directory is not writable.
- No network access, no runtime downloads.
- The binary is **unsigned**; Windows SmartScreen may show a warning.

See [docs/portable-app.md](docs/portable-app.md).

## BLE connection instructions

1. Flash the firmware and power the ESP32 via USB.
2. Ensure Windows Bluetooth is enabled.
3. Launch `SoilSense.exe`.
4. Click **Scan**, select the `SoilSense` device, click **Connect**.
5. Live readings will appear when the device notifies or when you click **Refresh**.

BLE protocol details: [docs/ble-protocol.md](docs/ble-protocol.md).

## Calibration instructions

1. Connect to the device.
2. Place the probe in dry air (or your chosen dry reference).
3. Click **Use current raw as dry** (or enter the raw value) and apply.
4. Place the probe in water/wet soil up to the sensor's marked line.
5. Click **Use current raw as wet** and apply.
6. Click **Save on device (NVS)** (or let auto-save persist).

Notes:
- Dry/wet must differ by at least 100 ADC counts.
- Reversed sensor orientation is supported.
- Calibration is empirical and sensor/soil dependent.

## Power management behavior

- USB-powered only.
- Normal mode: periodic sampling + LCD + BLE notifications.
- Optional deep sleep: when `sleepIntervalMs > 0` and no BLE client is connected, ESP32 sleeps between cycles.
- **During deep sleep BLE is unavailable**; the desktop app cannot receive notifications until the device wakes.
- For live desktop monitoring, keep sleep interval at `0`.

See [docs/power-management.md](docs/power-management.md).

## Notifications limitations

- Notifications are generated locally by the desktop app from received BLE data.
- They work only while the app is running and receiving data.
- No notifications when: app is closed, device disconnected, Bluetooth off, or ESP32 sleeping.
- User controls: enable/disable, per-type toggles, cooldown.

## CI / GitHub Actions

- `firmware-ci.yml` - PlatformIO build + static checks + firmware artifacts
- `windows-ci.yml` - fmt/clippy/test + Windows release build + portable exe artifact
- `security.yml` - cargo audit + gitleaks secret scan
- `release.yml` - tag/manual release with firmware + exe + SHA256 checksums

See [docs/github-actions.md](docs/github-actions.md).

## Troubleshooting

- **LCD blank:** check wiring, contrast pot on backpack, I2C address (0x27 vs 0x3F), 5V vs 3.3V.
- **No BLE device found:** ensure ESP32 is powered, firmware flashed, Windows Bluetooth on, device not in deep sleep.
- **Sensor reads 0%/100% always:** calibrate dry/wet for your sensor; check probe wiring.
- **Sensor error shown:** probe disconnected/floating or calibration invalid.
- **App won't connect:** remove old pairing in Windows Bluetooth settings and retry; ensure device is advertising.
- **No notifications:** check app notification settings and Windows notification permissions.

## Project limitations

- No physical hardware validation was performed in this environment.
- Windows BLE behavior depends on adapter/driver quality.
- Deep sleep prevents live BLE monitoring.
- Sensor accuracy depends on calibration and probe placement.
- The Windows executable is unsigned.
- See [ISSUES.md](ISSUES.md) for tracked limitations.
