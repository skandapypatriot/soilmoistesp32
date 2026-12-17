# SoilSense Portable Windows App

## Portable behavior

The desktop app is distributed as a **single portable `.exe`** (`SoilSense.exe`).

- No installer
- No admin privileges required
- No background service
- No external runtime download
- No cloud account / no network access required

## Windows requirements

- Windows 10 or Windows 11 with Bluetooth LE support
- Bluetooth adapter/drivers enabled
- Windows Bluetooth permissions allowing desktop BLE access

The app uses native Windows BLE APIs (WinRT). It does not bundle its own Bluetooth driver.

## Data storage (portable mode)

The app stores local data in a user-controlled, portable-friendly way:

1. **Preferred (portable):** same folder as the `.exe` if that folder is writable
   - `soilsense-config.json` (preferences + known nodes, v2 format)
   - `soilsense-history-<nodeId>.json` (measurement history, one file per node)
2. **Fallback:** `%LOCALAPPDATA%\SoilSense\` if the exe folder is not writable

Legacy v1 files are migrated automatically on first launch:

- A v1 `soilsense-config.json` (bare preferences) is upgraded to the v2 shape; missing fields get defaults.
- A flat `soilsense-history.json` is split into per-node files (entries are assigned to the last selected node, or a `legacy` bucket) and the old file is renamed to `soilsense-history.json.migrated` — it is never deleted.

The app can run without pre-existing data files. Missing/corrupt files are handled gracefully by falling back to defaults.

## Export

Measurement history can be exported to CSV from the UI. The default export path is next to the app data directory.

## Notifications

- Local Windows notifications are generated from BLE data received by the app.
- Dry-soil alerts are per-node: each node has its own threshold, enable toggle, and cooldown (default 30 min) with recovery hysteresis; repeated dry readings never flood Windows.
- In-app toasts fade/slide in over the UI; Windows OS notifications use the local toast API.
- Notifications only work while the app is running (minimized/background counts as running).
- No notifications are delivered when the app is quit, the device is disconnected, or the ESP32 is in deep sleep.

## Background mode

- By default, closing the window minimizes SoilSense to the taskbar instead of exiting. The BLE worker/engine thread keeps running, so readings, history, and notifications continue while minimized.
- This is a normal minimized desktop window, not a Windows service: there is no tray icon, auto-start, or admin service. Use **Quit** (or disable `background_on_close` under Settings) to exit completely.
- If Windows suspends/throttles the app or the BLE radio sleeps, background readings may pause; the app never fakes data.

## Size / build

Release builds use:
- `opt-level = "z"`
- `lto = true`
- `codegen-units = 1`
- `panic = "abort"`
- `strip = true`

## Limitations

- Unsigned binary: Windows SmartScreen may warn.
- BLE behavior depends on Windows drivers/hardware.
- The app does not auto-install drivers or modify system settings.
