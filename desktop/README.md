# SoilSense Desktop (Windows)

Native Windows desktop application for SoilSense. Built with Rust + `eframe/egui`.

## Features

- Scan/connect to SoilSense ESP32 over BLE
- Live moisture %, raw ADC, status, timestamp
- Calibration (dry/wet) read/write
- Threshold and interval settings read/write
- Local notifications (dry, recovered, sensor error, disconnect)
- Animated gradient UI (aurora background, glass cards, gauge, sparkline, slide-in toasts)
- Background mode: closing the window minimizes to the taskbar and BLE monitoring + notifications continue (on by default; toggle under Settings)
- Local measurement history + CSV export
- Portable single-file `.exe` (no installer)

## Build (Windows)

```powershell
cd desktop
cargo build --release
```

The executable will be at `desktop\target\release\soilsense-desktop.exe`.

## Build checks

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
```

## Notes

- Real BLE functionality is only available on Windows 10/11 with BLE hardware/drivers.
- The app is portable. It stores `soilsense-config.json` and `soilsense-history.json` next to the executable when writable, otherwise falls back to `%LOCALAPPDATA%\SoilSense\`.
- Notifications are local to the running app. No notifications are generated when the app is closed or the device is disconnected/asleep.
- Background mode minimizes to the taskbar (there is no tray icon or auto-start-on-login). Use the **Quit** button (or turn Background mode off) to exit; minimizing the window normally also keeps monitoring active.
