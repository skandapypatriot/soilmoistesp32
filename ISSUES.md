# SoilSense Issues / Limitations

Tracked unresolved matters and known limitations. Status legend: `open`, `mitigated`, `blocked`, `resolved`.

## ISS-001
- **Description:** Default GPIO/I2C/LCD settings are based on common ESP32 dev board wiring and may not match every board or sensor variant.
- **Impact:** LCD may not display; sensor reading may be wrong pin; I2C failures on some boards.
- **Relevant files:** `firmware/include/config.h`, `docs/hardware.md`, `firmware/src/display.cpp`
- **Suggested resolution:** Verify board pinout, run an I2C scanner, and adjust config defaults or expose build flags per board.
- **Status:** open

## ISS-002
- **Description:** LCD I2C backpack address varies (commonly 0x27 or 0x3F).
- **Impact:** Blank LCD despite working firmware.
- **Relevant files:** `firmware/include/config.h`, `firmware/src/display.cpp`, `docs/hardware.md`
- **Suggested resolution:** Detect address at boot (scan) or provide a documented config command/build option.
- **Status:** mitigated (default documented; manual config supported in settings struct)

## ISS-003
- **Description:** BLE interoperability has not been validated on real Windows hardware with the target ESP32 + NimBLE stack.
- **Impact:** Connection/notification edge cases may appear (MTU, subscription timing, adapter quirks).
- **Relevant files:** `desktop/src/ble/windows_ble.rs`, `firmware/src/ble_manager.cpp`, `docs/ble-protocol.md`
- **Suggested resolution:** Test on Windows 10/11 with real hardware; capture logs and adjust characteristic/notification handling.
- **Status:** open

## ISS-004
- **Description:** Windows toast notifications use a generic PowerShell AppID fallback.
- **Impact:** Toasts may not appear on systems with restrictive notification settings or missing AppID registration.
- **Relevant files:** `desktop/src/services/notifications.rs`, `docs/portable-app.md`
- **Suggested resolution:** Add an optional app identity/shortcut install path or use a dedicated notification crate with explicit AppUserModelID handling.
- **Status:** open

## ISS-005
- **Description:** Deep sleep disables BLE connectivity; device is unreachable while sleeping.
- **Impact:** Desktop app cannot receive live data or connect during sleep windows.
- **Relevant files:** `firmware/src/main.cpp`, `docs/power-management.md`, `desktop/src/app.rs`
- **Suggested resolution:** Keep sleep disabled for interactive use; or implement a timed "config window" after boot.
- **Status:** mitigated (documented; sleep disabled by default)

## ISS-006
- **Description:** Sensor calibration is empirical and probe-dependent; no lab-grade calibration curve is implemented.
- **Impact:** Moisture % may not match other meters or soil types.
- **Relevant files:** `firmware/src/sensor.cpp`, `firmware/include/soil_math.h`, `docs/hardware.md`
- **Suggested resolution:** Allow per-probe calibration profiles; optionally support multi-point calibration in future.
- **Status:** open

## ISS-007
- **Description:** No physical hardware validation was performed in Codespaces (no ESP32, no sensor, no LCD, no Windows BLE radio test).
- **Impact:** Real-world issues may remain undetected.
- **Relevant files:** `firmware/`, `desktop/`, `docs/`
- **Suggested resolution:** Flash to ESP32, validate ADC readings, LCD output, BLE scan/connect/notify, and Windows app behavior.
- **Status:** blocked (no hardware in environment)

## ISS-008
- **Description:** USB power/noise can affect ADC readings on some boards.
- **Impact:** Noisy moisture readings.
- **Relevant files:** `firmware/src/sensor.cpp`, `docs/hardware.md`
- **Suggested resolution:** Add more filtering, use shielded wiring, add capacitor, or use external ADC if needed.
- **Status:** open

## ISS-009
- **Description:** Windows executable is unsigned.
- **Impact:** SmartScreen/AV warnings may appear.
- **Relevant files:** `.github/workflows/release.yml`, `docs/portable-app.md`
- **Suggested resolution:** Sign with a trusted code-signing certificate in a secure release pipeline.
- **Status:** open

## ISS-010
- **Description:** Local validation is done on Linux plus a cross-target (`x86_64-pc-windows-gnu`) check/clippy; the final native Windows release binary is built and tested in GitHub Actions.
- **Impact:** Native Windows linking/runtime behavior is confirmed by CI, not by a local Windows machine.
- **Relevant files:** `desktop/`, `.github/workflows/windows-ci.yml`
- **Suggested resolution:** Keep Windows CI green and smoke-test each release `.exe` on a real Windows 10/11 machine with BLE hardware.
- **Status:** mitigated (cross-target check/clippy + Linux tests pass; Windows CI covers native build)

## ISS-011
- **Description:** Background mode keeps a normal minimized window (no system tray icon, no auto-start on login, no Windows service).
- **Impact:** Closing/minimizing keeps BLE monitoring and notifications alive, but the app must be started manually after reboot and appears in the taskbar.
- **Relevant files:** `desktop/src/app.rs`, `desktop/src/engine.rs`, `docs/portable-app.md`
- **Suggested resolution:** Optionally add tray icon support with a notification-area menu if desired, while keeping the app portable and service-free.
- **Status:** open (documented limitation)

## ISS-012
- **Description:** The desktop app supports a single active BLE connection at a time. Multiple nodes can be discovered/saved with per-node thresholds, alert settings, and history, but only one node streams live data; the WinRT backend manages one GATT link.
- **Impact:** With several SoilSense nodes in range, only the connected node shows live readings; the others show last-known/saved state.
- **Relevant files:** `desktop/src/ble/windows_ble.rs`, `desktop/src/engine.rs`
- **Suggested resolution:** Extend the backend to a per-device connection state machine (N simultaneous GATT connections) if multi-node live monitoring is required; the domain layer (history/alerts) is already per-node and ready.
- **Status:** open (documented limitation)

## ISS-013
- **Description:** The UI design template referenced soil temperature, battery level, and EC readings. The ESP32 firmware does not provide these sensors/values, so they are not displayed (no fabricated data).
- **Impact:** The secondary telemetry strip shows only what the device actually reports (raw ADC, RSSI, sampling interval, last packet, daily average, watering needed).
- **Relevant files:** `firmware/src/sensor.cpp`, `desktop/src/app.rs`
- **Suggested resolution:** Add temperature/battery sensing to the firmware and extend the measurement JSON + protocol doc if those metrics are wanted.
- **Status:** open (documented gap)

## ISS-014
- **Description:** `cargo audit` flags `webbrowser 0.8.15` (RUSTSEC-2026-0257, Unix-only `BROWSER` env argument injection). It is a transitive dependency of eframe 0.27 → egui-winit's `links` feature, which eframe enables unconditionally and cannot be disabled within the 0.27 line; the patched version (>=1.2.2) is semver-incompatible.
- **Impact:** None for SoilSense in practice: the app never opens URLs and the vulnerable code path is Unix-only. The Security workflow ignores this single advisory with an inline justification.
- **Relevant files:** `.github/workflows/security.yml`, `desktop/Cargo.toml`
- **Suggested resolution:** Upgrade to egui/eframe 0.29+ (which drops or fixes the webbrowser dependency) as a separate migration effort; remove the `--ignore` then.
- **Status:** mitigated (documented ignore; revisit on egui major upgrade)

## ISS-015
- **Description:** Several transitive crates are flagged as *unmaintained* by `cargo audit` (chrono, derivative, instant, paste, ttf-parser, zbus_names, zvariant, zvariant_derive). These are warnings, not vulnerabilities, and do not fail CI; they come from the egui 0.27 / winit 0.29 dependency tree.
- **Impact:** No known exploitable issue; long-term maintenance risk only.
- **Relevant files:** `desktop/Cargo.toml`
- **Suggested resolution:** Same egui/eframe major upgrade as ISS-014; alternatively pin/replace individual crates where feasible.
- **Status:** open (accepted warnings)
