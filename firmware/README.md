# SoilSense Firmware

ESP32 firmware for the SoilSense capacitive soil moisture monitor.

## What it does

- Reads a capacitive soil moisture sensor via ADC (averaged, filtered)
- Maps raw ADC to moisture % using configurable dry/wet calibration (supports reversed sensors)
- Shows status on a 16x2 HD44780 LCD (I2C backpack)
- Exposes readings and configuration over BLE (GATT)
- Persists settings in NVS (Preferences)
- Optional deep-sleep power saving when BLE is not connected (USB-powered device; sleep is optional)

## Build

```bash
cd firmware
pio run -e esp32dev
```

## Upload

```bash
cd firmware
pio run -e esp32dev -t upload --upload-port /dev/ttyUSB0
```

## Monitor

```bash
pio device monitor -b 115200
```

## Configuration

Defaults are in `include/config.h`. Key defaults:

- ADC pin: GPIO 34
- I2C SDA/SCL: 21/22
- LCD address: 0x27
- Sampling interval: 5000 ms
- Sleep interval: 0 ms (disabled)

Calibration and settings can be updated over BLE from the desktop app and are saved to NVS.
Dry/wet calibration values are raw ADC endpoints. The separate moisture thresholds mark dry soil, clear a dry condition, and flag excessive moisture; they are percentages and are not species-specific.

The serial monitor reports the active sensor configuration and each completed measurement, including raw ADC, calculated moisture, validity, and status. Use these records to distinguish unstable readings, calibration issues, and a disconnected probe.

## Notes

- Moisture % is an empirical calibration based on your sensor and soil, not a laboratory measurement.
- Do not power sensors from voltages outside ESP32 ADC limits. Capacitive sensors are typically 3.3V.
- If the LCD stays blank, verify I2C address (often 0x27 or 0x3F) and wiring.
