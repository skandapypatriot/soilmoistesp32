# SoilSense Hardware

## Components

- ESP32 development board (USB-powered)
- Capacitive soil moisture sensor (analog output, 3.3V compatible)
- 16x2 HD44780 character LCD with I2C backpack (PCF8574-type, common)
- Jumper wires / USB cable

## Wiring (defaults)

These are the firmware defaults (see `firmware/include/config.h`). Adjust to match your board.

### Capacitive soil moisture sensor

| Sensor pin | ESP32 pin | Notes |
|---|---|---|
| VCC | 3.3V | **Use 3.3V** for ESP32 ADC compatibility |
| GND | GND | Common ground |
| AOUT | GPIO 34 | ADC1 input-only pin (default) |

Notes:
- GPIO 34-39 are input-only and work well for ADC reads.
- Avoid ADC2 pins when using Wi-Fi (not used here, but ADC1 is still preferred).
- Keep sensor wiring short and away from noisy power lines where possible.

### 16x2 LCD I2C backpack

| LCD backpack pin | ESP32 pin | Notes |
|---|---|---|
| VCC | 5V (or 3.3V depending on module) | Most backpacks expect 5V; LCD contrast may be poor at 3.3V |
| GND | GND | Common ground |
| SDA | GPIO 21 | Default I2C SDA |
| SCL | GPIO 22 | Default I2C SCL |

## I2C Address

- Common addresses: `0x27` (default) or `0x3F`.
- The firmware default is `0x27`. If the display is blank, scan the I2C bus and update the config.
- The desktop app shows the configured LCD address in hex.

## Power

- The ESP32 is powered **exclusively via USB**.
- No battery, charging circuit, or BMS is included or supported.
- Deep sleep is an optional power-saving mode; it is not a battery feature.

## Sensor Calibration Notes

- Capacitive sensors vary by model and batch.
- Typical orientation: dry air gives a *higher* raw ADC value, wet water/soil gives a *lower* raw value.
- Some sensors are reversed; SoilSense supports reversed calibration ranges.
- Moisture % is an empirical mapping based on your calibration points, not a lab measurement.

## Practical Tips

- Calibrate "dry" with the probe in dry air (or dry soil, depending on your preference).
- Calibrate "wet" with the probe in water or fully saturated soil (be mindful of sensor max water line).
- Secure the electronics away from water. Only the sensor probe is meant to get wet.
