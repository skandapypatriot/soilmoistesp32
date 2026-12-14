# SoilSense Power Management

## Power Source

SoilSense is powered **exclusively via USB**. There is no battery subsystem, no charger, and no BMS.

## Operating Modes

### 1. Normal monitoring (default)

- Reads sensor at `samplingIntervalMs` (default 5000 ms)
- Updates LCD
- Updates BLE characteristics and sends notifications when values change (or on key events)
- BLE advertising remains active when disconnected (device discoverable)

This is the recommended mode for desktop monitoring.

### 2. Active BLE configuration/monitoring

When a BLE client (desktop app) is connected:
- The device keeps BLE active
- Commands/config writes are accepted
- Settings can be saved to NVS (`save_settings` command or auto-save after changes)

BLE connectivity and LCD continue to work normally in this mode.

### 3. Optional deep sleep (power saving)

If `sleepIntervalMs > 0` and **no BLE client is connected**:
- After a sampling cycle, the firmware enters ESP32 deep sleep for `sleepIntervalMs`
- Wake-up is by timer
- After wake, the device boots again, reads the sensor, updates LCD/BLE, then may sleep again

**Important tradeoffs:**
- **Deep sleep terminates BLE connectivity.** The desktop app cannot receive live notifications while the ESP32 is sleeping.
- The device is not continuously discoverable/connected during sleep.
- For interactive configuration, keep `sleepIntervalMs = 0` or connect from the desktop app (sleep is suppressed while connected).

## Why sleep is optional on USB

Because the device is USB-powered, deep sleep is not required for battery life. It is provided as an optional low-activity mode (e.g., for lower power draw on a USB source or to reduce sensor polling frequency).

## Wake-up Behavior

- Timer wake only (configured by `sleepIntervalMs`).
- No button/touch wake is configured by default.
- On wake, the firmware performs a normal boot.

## Recommendations

- Desktop live monitoring: `sleepIntervalMs = 0`
- Low-frequency sampling: increase `samplingIntervalMs` (e.g. 60000 ms) before using deep sleep
- If you enable deep sleep, expect the desktop app to show disconnected until the next wake window (and even then it will only be reachable briefly unless sleep is disabled)
