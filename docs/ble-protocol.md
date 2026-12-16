# SoilSense BLE Protocol (v1)

This document defines the GATT protocol used by the SoilSense ESP32 firmware and the Windows desktop application. Both sides must follow this spec.

## Identity

- **Device name prefix**: `SoilSense` (default full name `SoilSense`; configurable)
- **Advertising**: advertises the SoilSense service UUID
- **Desktop discovery**: matches the service UUID, so custom or omitted device names do not prevent detection
- **Protocol version**: `1`

## Service

| Name | UUID |
|---|---|
| SoilSense Service | `7b1f0001-3c6a-4a2b-9d61-6c2f4f000001` |

## Characteristics

| Name | UUID | Properties | Format | Description |
|---|---|---|---|---|
| Device Info | `7b1f0002-3c6a-4a2b-9d61-6c2f4f000001` | READ | UTF-8 string | e.g. `SoilSense ESP32` |
| Firmware Version | `7b1f0003-3c6a-4a2b-9d61-6c2f4f000001` | READ | UTF-8 string | e.g. `1.0.0` |
| Moisture Percent | `7b1f0004-3c6a-4a2b-9d61-6c2f4f000001` | READ, NOTIFY | uint8 (1 byte) | 0-100 |
| Raw ADC | `7b1f0005-3c6a-4a2b-9d61-6c2f4f000001` | READ, NOTIFY | uint16 LE (2 bytes) | 0-4095 |
| Sensor Status | `7b1f0006-3c6a-4a2b-9d61-6c2f4f000001` | READ, NOTIFY | UTF-8 JSON | Measurement snapshot (see below) |
| Calibration | `7b1f0007-3c6a-4a2b-9d61-6c2f4f000001` | READ, WRITE | UTF-8 JSON | `{"dry":<u16>,"wet":<u16>}` |
| Thresholds | `7b1f0008-3c6a-4a2b-9d61-6c2f4f000001` | READ, WRITE | UTF-8 JSON | `{"dryThreshold":<u8>,"wetRecovery":<u8>}` |
| Sampling Interval | `7b1f0009-3c6a-4a2b-9d61-6c2f4f000001` | READ, WRITE | uint32 LE (4 bytes) | milliseconds (1000-3600000) |
| Sleep Interval | `7b1f000a-3c6a-4a2b-9d61-6c2f4f000001` | READ, WRITE | uint32 LE (4 bytes) | milliseconds (0 disables auto-sleep) |
| Config | `7b1f000b-3c6a-4a2b-9d61-6c2f4f000001` | READ, WRITE | UTF-8 JSON | Full config snapshot |
| Command | `7b1f000c-3c6a-4a2b-9d61-6c2f4f000001` | WRITE | UTF-8 string | Command (see below) |
| Measurement | `7b1f000d-3c6a-4a2b-9d61-6c2f4f000001` | READ, NOTIFY | UTF-8 JSON | Measurement snapshot |

## Measurement / Status JSON

```json
{
  "status": "ok",
  "valid": true,
  "moisturePercent": 42,
  "rawAdc": 2500,
  "timestampMs": 123456
}
```

Fields:
- `status`: one of `ok`, `dry`, `wet`, `disconnected`, `out_of_range`, `cal_invalid`
- `valid`: boolean; `false` when sensor reading is not trustworthy
- `moisturePercent`: 0-100
- `rawAdc`: 0-4095 (ESP32 12-bit ADC)
- `timestampMs`: device uptime milliseconds (not wall-clock time)

## Config JSON

```json
{
  "dry": 3200,
  "wet": 1400,
  "dryThreshold": 30,
  "wetRecovery": 40,
  "wetThreshold": 80,
  "samplingIntervalMs": 5000,
  "sleepIntervalMs": 0,
  "lcdEnabled": true,
  "lcdAddress": 39,
  "name": "SoilSense"
}
```

Notes:
- `lcdAddress` is a decimal number in JSON (39 = 0x27). The desktop app displays it in hex.
- `name` is 1-23 ASCII characters (`a-zA-Z0-9-_ space`).
- `dryThreshold` marks soil that needs water; `wetRecovery` is the point at which a dry condition clears; `wetThreshold` marks excessive moisture. These percentages are configurable and are not species-specific.

## Commands

Write a UTF-8 string to the Command characteristic:

| Command | Effect |
|---|---|
| `ping` | Liveness no-op |
| `reread_sensor` | Force an immediate sensor reading and notify |
| `save_settings` | Persist current in-memory settings to NVS |
| `reset_defaults` | Reset settings to defaults and persist |
| `set_dry_here` | Set dry calibration to the current raw reading (mark dirty; follow with `save_settings` or wait for auto-save) |
| `set_wet_here` | Set wet calibration to the current raw reading |
| `reboot` | Save if dirty, then restart the device |

Unknown commands are ignored.

## Validation & Errors

- The firmware validates all incoming settings. Invalid writes are ignored (no partial apply).
- Calibration: values must be 0-4095, different, and separated by >= 100 counts.
- Thresholds: 0-100, and `dryThreshold < wetRecovery`.
- Sampling interval: 1000-3600000 ms.
- Sleep interval: 0-3600000 ms (0 disables auto-sleep).
- The desktop app must perform the same validation before writing.

## Notifications

The firmware notifies on:
- measurement changes (moisture/raw/status)
- connection (initial snapshot)
- explicit `reread_sensor` command

Clients should subscribe to `Measurement` (primary) and may also subscribe to `Moisture Percent`, `Raw ADC`, and `Sensor Status` for lightweight updates.

## Compatibility

- This is protocol v1. Future versions must keep backward-compatible behavior where possible and update this document.
- The desktop app reads `Firmware Version` and displays it; it does not block on unknown minor versions.

## Limitations

- No authentication/pairing beyond OS-level BLE. Intended for local hobbyist use.
- Single central connection is the expected model (ESP32 BLE).
- Deep sleep ends BLE connectivity; the device will not be reachable until it wakes.
