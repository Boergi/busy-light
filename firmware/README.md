# Busy Light – Firmware

PlatformIO-Projekt für den **Waveshare RP2040-Zero** (Arduino-Pico-Core von Earle Philhower, Env `rp2040zero`) und die **Seeed Studio XIAO ESP32-C3** und **-C5** (Arduino-ESP32 über die pioarduino-Plattform, Envs `xiao_esp32c3` und `xiao_esp32c5`). Alle sprechen dasselbe Protokoll, die App erkennt alle. Die offizielle PlatformIO-Plattform `espressif32` kennt den C5 nicht; deshalb nutzen beide XIAO-Envs pioarduino (Abschnitt `[esp32_platform]` in `platformio.ini`).
Das serielle Protokoll zur Desktop-App steht in [`../PROTOCOL.md`](../PROTOCOL.md).

## Verdrahtung

### Seeed Studio XIAO ESP32-C3

| XIAO ESP32-C3 | WS2812-Streifen (13 mm) |
|---|---|
| D10 (GPIO10) | DIN – über einen Widerstand von ca. 330 Ω |
| 5V (USB VBUS) | +5V |
| GND | GND |

- Alle drei Pins liegen auf derselben Längsseite (5V, GND, 3V3, **D10** von der USB-Buchse aus gezählt).
- D0 (GPIO2) und D8/D9 (GPIO8/9) sind Strapping-Pins des ESP32-C3 und deshalb nicht für den Streifen gedacht.
- Der XIAO hat keine RGB-LED auf der Platine, die Status-LED entfällt.
- Den mitgelieferten Antennenstecker braucht es nicht (kein WLAN/BLE).

### Seeed Studio XIAO ESP32-C5

Gleiche Bauform und Pinbelegung wie der C3: Streifen an **D10 (GPIO10)**, 5V und GND wie oben. Die Firmware nimmt den Pin als `D10` aus der Board-Definition (`seeed_xiao_esp32c5`). Die Onboard-LED (GPIO27) ist einfarbig und wird nicht genutzt. Der Bootloader liegt beim C5 an Adresse 0x2000 statt 0x0; das beachtet die App beim Flashen.

### Waveshare RP2040-Zero

| RP2040-Zero | WS2812-Streifen (13 mm) |
|---|---|
| GPIO0 | DIN – über einen Widerstand von ca. 330 Ω |
| 5V (USB VBUS) | +5V |
| GND | GND |

- Empfohlen: Elko mit 100 µF (10 V) direkt am Streifen zwischen +5V und GND, Minus an GND. Größer nicht: Am USB-Port verursacht ein großer Elko beim Einstecken einen Stromstoß, bei dem manche Ports kurz abschalten.
- Die Onboard-LED (GPIO16) zeigt den Zustand gedimmt mit an.
- LED-Anzahl 1–60 (Default 8). Die Firmware begrenzt den geschätzten Strom auf 400 mA.
- Sind Rot und Grün vertauscht: `STRIP_COLOR_ORDER` bzw. `ONBOARD_COLOR_ORDER` in `src/leds.h` umstellen (`NEO_GRB` ↔ `NEO_RGB`).

## Flashen

Am einfachsten über die App: Sie bringt die Firmware für alle Boards mit, erkennt das Board und spielt die passende Version auf (siehe `../app/README.md`, „Firmware aufspielen“). Nach Änderungen an der Firmware `../app/scripts/bundle-firmware.sh` ausführen und die App neu bauen. Von Hand geht es so:

### XIAO ESP32-C3 / -C5

```sh
pio run -e xiao_esp32c3 -t upload   # bzw. -e xiao_esp32c5
```

Der ESP32 flasht über sein natives USB ohne Tastendruck. Klappt das nicht, **BOOT** gedrückt halten, kurz **RESET** drücken, BOOT loslassen und erneut hochladen.

### RP2040-Zero

1. **BOOT**-Taste gedrückt halten, USB einstecken, loslassen → Laufwerk `RPI-RP2` erscheint.
2. `pio run -e rp2040zero -t upload`
   – oder `.pio/build/rp2040zero/firmware.uf2` (nach `pio run`) auf das Laufwerk ziehen.

Ist die Firmware schon drauf, klappt `pio run -t upload` meist auch ohne BOOT-Taste.

## Von Hand testen

```sh
pio device monitor -e xiao_esp32c3   # bzw. -e rp2040zero
```

Befehle eintippen und mit Enter abschicken (Groß-/Kleinschreibung egal):

```
PING            -> PONG busylight 1.0.0
STATE busy      -> OK   (rot)
COLOR 0 0 255   -> OK   (blau)
EFFECT pulse    -> OK
BRIGHT 64       -> OK   (wird gespeichert)
COUNT 12        -> OK   (wird gespeichert)
TIMEOUT 0       -> OK   (Watchdog aus, sonst geht die Lampe nach 30 s ohne Befehl aus)
GET             -> OK state=custom color=0,0,255 effect=pulse bright=64 count=12 timeout=0 fw=1.0.0
```

Fehler werden mit `ERR <grund>` beantwortet, z. B. `ERR out_of_range`.

## Unit-Tests

Parser, Effekte und Strombegrenzung laufen ohne Hardware:

```sh
pio test -e native
```
