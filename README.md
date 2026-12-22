# Busy Light

USB-Leuchte, die rot wird, sobald ein Programm das Mikrofon benutzt.

- [`app/`](app/README.md): Tray-App für macOS, Windows und Linux (Rust). Sie bringt die Firmware mit und kann sie aufspielen.
- [`firmware/`](firmware/README.md): Firmware für RP2040-Zero und XIAO ESP32-C3/-C5 (PlatformIO)
- [`PROTOCOL.md`](PROTOCOL.md): serielles Protokoll zwischen App und Firmware

Das Gehäuse zum Drucken liegt in einem eigenen Repo.

## Lizenz

Der Code in diesem Repo steht unter der [MIT-Lizenz](LICENSE).

Die fertigen Firmware-Dateien in `app/firmware/` enthalten außerdem Bibliotheken Dritter mit eigenen Lizenzen, darunter die Arduino-Cores für RP2040 und ESP32 und Adafruit NeoPixel (LGPL). Mit `app/scripts/bundle-firmware.sh` lassen sie sich aus den Quellen neu bauen.
