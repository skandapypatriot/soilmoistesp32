# Contributing to SoilSense

Thanks for your interest in SoilSense.

## Scope

SoilSense is intentionally small and local-only:
- ESP32 firmware (PlatformIO/Arduino/C++)
- Native Windows desktop app (Rust)
- Direct BLE communication

Please do not add cloud services, Wi-Fi features, mobile apps, or unrelated frameworks.

## Development

### Firmware
- Location: `firmware/`
- Build: `pio run -e esp32dev`
- Config defaults: `firmware/include/config.h`

### Desktop (Windows)
- Location: `desktop/`
- Format: `cargo fmt --all -- --check`
- Lint: `cargo clippy --all-targets --all-features -- -D warnings`
- Test: `cargo test --all`
- Build: `cargo build --release`

## Pull requests

- Keep changes focused and documented.
- Update `docs/ble-protocol.md` if you change BLE UUIDs or payloads (firmware and desktop must stay in sync).
- Do not commit secrets, signing keys, or build artifacts.
- Note any hardware assumptions or untested behavior in `ISSUES.md`.

## Reporting issues

Include:
- firmware version
- board/sensor/LCD details
- Windows version and Bluetooth adapter
- steps to reproduce
- logs/screenshots where relevant
