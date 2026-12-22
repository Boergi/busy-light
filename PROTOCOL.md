# Busy Light – serielles Protokoll (App ↔ Firmware)

Verbindliche Schnittstelle zwischen `app/` und `firmware/`. Änderungen hier immer in beiden Teilen nachziehen.

## Hardware-Eckdaten

- Boards: Waveshare RP2040-Zero (USB-C, USB-VID `0x2E8A`) oder Seeed Studio XIAO ESP32-C3 / ESP32-C5 (USB-C, USB-VID `0x303A`, beide gleiche Bauform und Belegung)
- Onboard-WS2812 (nur RP2040-Zero): GPIO16 (spiegelt den Zustand, als Status-LED)
- Externer WS2812-Streifen (13 mm breit): Daten an **GPIO0** (RP2040-Zero) bzw. **D10/GPIO10** (XIAO ESP32-C3 und -C5), Versorgung 5V-Pin (USB VBUS) + GND
- LED-Anzahl des Streifens einstellbar: 1–60, Default 8, im Flash gespeichert
- Strombudget: Firmware begrenzt die geschätzte Gesamtstromaufnahme auf 400 mA (≈ 20 mA pro Farbkanal bei 255)

## Transport

- USB-CDC-Seriell, 115200 Baud (bei CDC ohnehin egal)
- ASCII, ein Befehl pro Zeile, Zeilenende `\n` (ein `\r` davor wird ignoriert)
- Befehle sind case-insensitiv, Argumente durch Leerzeichen getrennt
- Jede Zeile bekommt genau eine Antwortzeile: `OK …` oder `ERR <grund>`

## Befehle

| Befehl | Antwort | Wirkung |
|---|---|---|
| `PING` | `PONG busylight <fw-version>` | Erkennung: die App schickt das an jeden Port und nimmt den, der so antwortet |
| `STATE <busy\|free\|away\|off>` | `OK` | Vordefinierte Zustände: busy = rot (255,0,0), free = grün (0,255,0), away = gelb (255,160,0), off = aus |
| `COLOR <r> <g> <b>` | `OK` | Freie Farbe, je 0–255 |
| `EFFECT <solid\|pulse\|blink>` | `OK` | Animation der aktuellen Farbe (pulse ≈ 2 s Periode, blink 1 Hz) |
| `BRIGHT <0-255>` | `OK` | Globale Helligkeit, im Flash gespeichert, Default 128 |
| `COUNT <1-60>` | `OK` | LED-Anzahl des Streifens, im Flash gespeichert |
| `TIMEOUT <sekunden>` | `OK` | Watchdog: kommt so lange keine Zeile, geht die Lampe auf `off`. 0 = aus. Default 30, nicht gespeichert |
| `BOOTLOADER` | `OK` bzw. `ERR unsupported` | Nur RP2040-Zero: Nach der Antwort startet das Board in den USB-Bootloader (Laufwerk `RPI-RP2`), die App kopiert dann die neue Firmware darauf. Die XIAO ESP32 antworten `ERR unsupported`; ihn setzt die App beim Flashen über USB-Serial/JTAG selbst zurück. Seit Firmware 1.1.0 |
| `GET` | `OK state=<s> color=<r>,<g>,<b> effect=<e> bright=<n> count=<n> timeout=<n> fw=<v>` | Aktuellen Zustand abfragen |

## Verhalten

- Nach dem Einschalten: kurze Startanimation, danach `off`
- Die App wiederholt den aktuellen Zustand alle 10 s als Heartbeat (beliebiger gültiger Befehl reicht)
- Fällt die App weg, schaltet der Watchdog die Lampe nach `TIMEOUT` aus
- Jede empfangene Zeile (auch eine ungültige) setzt den Watchdog zurück; `TIMEOUT` erlaubt 0–86400
- `COLOR` setzt den Zustand auf `custom` (so meldet es `GET`); `STATE`/`COLOR` lassen den Effekt unverändert; `STATE off` setzt die Farbe auf 0,0,0
- Fehlergründe sind einzelne snake_case-Wörter: `unknown_command`, `missing_argument`, `too_many_arguments`, `invalid_number`, `out_of_range`, `invalid_state`, `invalid_effect`, `line_too_long`, `empty_line`, `unsupported`
- Das Strombudget gilt nur für den Streifen, nicht für die Onboard-LED
