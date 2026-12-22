# Busy Light – Tray-App

Kleine Tray-App (Rust, eine Binary, kein Webview) für macOS, Windows und Linux. Sie erkennt, ob ein Programm gerade das Mikrofon benutzt, und schaltet das Busy Light (RP2040-Zero + WS2812) per USB-Seriell auf Rot. Das Protokoll steht in [`../PROTOCOL.md`](../PROTOCOL.md).

## Bedienung (Tray-Menü)

- **Automatisch (Mikrofon)**: Eine Meeting-App nimmt auf → rot, sonst bei gesperrtem Bildschirm gelb (abwesend), sonst „Ohne Mikrofon“-Zustand (grün oder aus). Diktieren, Sprachnotizen, Siri oder Claude lösen nicht aus. Das Mikrofon hat Vorrang: Wer mit gesperrtem Bildschirm telefoniert, bleibt rot.
- **Abwesend, wenn gesperrt**: an (Standard) = im Automatik-Modus gelb, solange der Bildschirm gesperrt ist. Die manuellen Modi bleiben davon unberührt.
- **Meeting-Apps (Auto)**: „Nur Meeting-Apps schalten auf Beschäftigt“ (an = Positivliste, aus = jede App), „„X“ als Meeting-App eintragen“ für die App, die gerade aufnimmt, und „Liste bearbeiten …“ (öffnet `config.toml`, Änderungen gelten sofort nach dem Speichern)
- Die zweite Zeile im Menü zeigt, welche App gerade das Mikrofon benutzt, z. B. „Mikrofon: zoom.us“ oder „Mikrofon: Claude Helper (keine Meeting-App)“, bei gesperrtem Bildschirm mit dem Zusatz „· Bildschirm gesperrt“
- **Beschäftigt / Frei / Abwesend / Aus**: manuell. Gilt, bis wieder „Automatisch“ gewählt wird
- **LED-Anzahl**, **Helligkeit**, **Effekt bei Beschäftigt** (dauerhaft/pulsierend), **Ohne Mikrofon (Auto)**, **Bei Anmeldung starten**
- Tastenkürzel **⌘⌥B** (macOS) bzw. **Strg+Alt+B**: schaltet zwischen „Beschäftigt“ und „Automatisch“ um
- **Beenden** schaltet die Lampe vorher aus

Das Tray-Icon hat die Farbe des aktuellen Zustands. Die oberste Menüzeile zeigt, ob ein Gerät verbunden ist.

## Gerät

Die App sucht alle 2 s nach USB-Seriell-Ports mit der Vendor-ID `0x2E8A` (RP2040) oder `0x303A` (Espressif, XIAO ESP32-C3), schickt `PING` und nimmt den Port, der mit `PONG busylight …` antwortet. Beim Verbinden setzt sie `TIMEOUT 30`, `COUNT`, `BRIGHT` und den Zustand. Danach wiederholt sie den Zustand alle 10 s als Heartbeat. Wird das Gerät abgezogen, verbindet sie sich nach dem Wiedereinstecken automatisch neu. Stürzt die App ab, geht die Lampe nach 30 s aus.

## Firmware aufspielen

Die App bringt die Firmware für beide Boards mit und spielt sie selbst auf. Ein PlatformIO oder Treiber ist dafür nicht nötig.

- **Ältere Busy-Light-Firmware:** Meldet die Lampe beim Verbinden eine ältere Version als die eingebaute, aktualisiert die App sie automatisch. Das passiert einmal pro Port und App-Start. Im Menü steht derweil „Firmware wird aufgespielt …“.
- **Leeres oder fremd programmiertes Board:** Die App fragt nach, bevor sie etwas überschreibt.
  - **RP2040-Zero:** BOOT gedrückt halten und das Board einstecken. Es meldet sich dann als Laufwerk `RPI-RP2`.
  - **XIAO ESP32-C3 / -C5:** einfach einstecken. Antwortet er zweimal nicht auf `PING`, erscheint die Nachfrage.
- **Von Hand:** Menü → „Firmware … neu aufspielen“.

Welches Board dranhängt, erkennt die App an der USB-Hersteller-ID: `0x2E8A` ist der RP2040, `0x303A` ein XIAO ESP32. Das klappt auch bei leeren Boards. C3 und C5 melden dieselbe Kennung. Welcher Chip es ist, fragt die App beim Flashen den ROM-Bootloader und wählt danach die passende Firmware.

So wird geflasht:

- **RP2040-Zero:**
  1. Die App schickt `BOOTLOADER` an die Lampe. Firmware 1.0.0 kennt den Befehl noch nicht, dann greift der 1200-Baud-Trick des Arduino-Pico-Cores.
  2. Die App wartet auf das Laufwerk `RPI-RP2`, erkannt an `INFO_UF2.TXT`.
  3. Sie kopiert die UF2-Datei darauf.

  Das Board startet danach von selbst neu. macOS meldet dabei eventuell „Volume nicht korrekt ausgeworfen“, das ist harmlos.
- **XIAO ESP32-C3 / -C5:** Das erledigt die Bibliothek `espflash`. Sie setzt den Chip über das eingebaute USB-Serial/JTAG in den ROM-Bootloader zurück. Geschrieben werden:
  - **beim Update:** `boot_app0` (0xE000) und die App (0x10000). Die gespeicherten Einstellungen bleiben dabei erhalten.
  - **bei einem leeren Chip zusätzlich:** Bootloader (C3: 0x0, C5: 0x2000) und Partitionstabelle (0x8000).

Von der Kommandozeile geht es auch, z. B. zum ersten Aufspielen oder zur Fehlersuche:

```bash
busylight --flash                      # erstes erkanntes Board (oder: --flash /dev/cu.usbmodem2101)
busylight --send PING "STATE busy" GET # Befehle schicken, Antworten anzeigen; wait=1000 pausiert
busylight --reset                      # XIAO ESP32 über den Bootloader neu starten (wenn er hängt)
```

**XIAO ESP32-C5 hängt nach einem Reset:** Wird der Port in den ersten Sekunden nach einem Neustart geöffnet, setzt das USB-Serial/JTAG den Chip zurück. Danach scheitert beim C5 die PSRAM-Einrichtung (`psram_mspi: Failed to allocate dummy cacheline`), und die Firmware antwortet nicht mehr. Ein weiterer Reset über RTS hilft nicht, nur Aus- und Einstecken oder ein Start über den ROM-Bootloader. Die App macht das selbst: Antwortet ein XIAO ESP32 nicht auf `PING`, startet sie ihn einmal über den Bootloader neu (wie nach dem Flashen) und versucht es 15 s später erneut. Nach einem eigenen Update wartet sie beim ESP32 außerdem 6 s, bevor sie den Port öffnet.

Die Firmware wird beim Bauen der App eingebettet. Vorher einmal bündeln:

```bash
./scripts/bundle-firmware.sh
```

Das Skript baut alle drei PlatformIO-Umgebungen und legt die Dateien in `app/firmware/` ab. Es prüft auch, dass die ESP32-Adressen noch stimmen. Fehlt `app/firmware/`, baut die App trotzdem, kann dann aber nicht flashen.

## Konfiguration

Die Einstellungen werden automatisch in `config.toml` gespeichert:

| OS | Pfad |
|---|---|
| macOS | `~/Library/Application Support/de.busylight.BusyLight/config.toml` |
| Windows | `%APPDATA%\busylight\BusyLight\config\config.toml` |
| Linux | `~/.config/busylight/config.toml` |

Zusätzliche Optionen gibt es nur in der Datei: `hotkey = false` schaltet das Tastenkürzel ab. `port = "COM5"` legt einen festen Port fest. Mit `probe_all_ports = true` schickt die App `PING` auch an USB-Ports mit anderer Vendor-ID. Vorsicht: Das kann andere Arduinos zurücksetzen.

`away_when_locked = false` schaltet „Abwesend, wenn gesperrt“ ab (geht auch im Menü; Änderungen in der Datei gelten sofort). Die Sperre wird jede Sekunde abgefragt:

- **macOS**: `CGSessionCopyCurrentDictionary()`, Schlüssel `CGSSessionScreenIsLocked`
- **Windows**: Lässt sich der Eingabe-Desktop nicht öffnen oder heißt er nicht `Default` (sondern `Winlogon`), ist gesperrt
- **Linux**: `loginctl show-session <Sitzung> -p LockedHint` (Sitzung aus `$XDG_SESSION_ID`, sonst die grafische Sitzung des Benutzers). Setzt die Bildschirmsperre `LockedHint` nicht, erkennt die App die Sperre nicht

Schlägt die Abfrage fehl, gilt der Bildschirm als nicht gesperrt. `busylight --lock` zeigt den erkannten Zustand.

## Bauen

Voraussetzung ist Rust (stable, ≥ 1.75) via [rustup](https://rustup.rs).

```sh
cargo build --release      # Binary: target/release/busylight(.exe)
cargo test                 # Protokoll-, pactl-, Meeting-Listen-, Sperr- und Config-Tests
```

**macOS**: Xcode Command Line Tools (`xcode-select --install`). Die App erscheint nur in der Menüleiste, nicht im Dock.

**Windows**: MSVC-Toolchain (Visual Studio Build Tools). Release-Builds öffnen kein Konsolenfenster.

**Linux** (Debian/Ubuntu):

```sh
sudo apt install build-essential pkg-config libgtk-3-dev libxdo-dev \
    libayatana-appindicator3-dev libudev-dev
```

Zur Laufzeit wird `pactl` gebraucht (Paket `pulseaudio-utils`; funktioniert auch mit PipeWire über `pipewire-pulse`). Der Benutzer muss Zugriff auf `/dev/ttyACM*` haben, meist über die Gruppe `dialout` bzw. `uucp`. Unter GNOME braucht der Tray die Extension „AppIndicator and KStatusNotifierItem Support“. Das globale Tastenkürzel funktioniert nur unter X11, nicht unter reinem Wayland.

## Installer bauen

Die Skripte in `packaging/` legen alles in `dist/` ab. Die Firmware in `firmware/` wird wie beim normalen Build eingebettet. Das App-Icon zeichnet `packaging/make_icon.py` (nur Python-Standardbibliothek).

| Skript | Läuft auf | Ergebnis |
|---|---|---|
| `packaging/build-macos.sh` | macOS | `Busy Light.app` (Universal: Apple Silicon + Intel, ab macOS 11), `BusyLight-<version>.dmg` |
| `packaging/build-windows.sh` | macOS oder Linux | `busylight.exe`, `BusyLight-<version>-setup.exe` |
| `packaging/build-linux-container.sh [amd64\|arm64]` | macOS/Linux mit podman oder docker | `busylight_<version>_<arch>.deb` |
| `packaging/build-linux.sh` | Debian/Ubuntu direkt | `busylight_<version>_<arch>.deb` |

Benötigte Werkzeuge:

- **macOS**: Xcode Command Line Tools. Das Skript holt das Rust-Target `x86_64-apple-darwin` selbst.
- **Windows-Installer**: `brew install mingw-w64 makensis` (Debian: `gcc-mingw-w64-x86-64 nsis`). Gebaut wird mit dem Target `x86_64-pc-windows-gnu`, Visual Studio ist nicht nötig. Icon und Versionsinfo landen per `windres` in der `.exe`.
- **Linux im Container**: podman oder docker. Gebaut wird in `rust:1-bookworm` (Debian 12), das Paket läuft also auf Debian 12+ und Ubuntu 22.04+. Auf Apple Silicon wird amd64 im Container cross-kompiliert, nicht emuliert.

### Installieren

- **macOS**: DMG öffnen und „Busy Light“ in „Programme“ ziehen. Die App ist nur ad hoc signiert, nicht notarisiert. Beim ersten Start meldet macOS deshalb, dass der Entwickler nicht verifiziert werden kann. Abhilfe: im Finder Rechtsklick auf die App → „Öffnen“ → „Öffnen“, oder nach dem Startversuch unter Systemeinstellungen → Datenschutz & Sicherheit → „Dennoch öffnen“. Danach startet sie normal. Sie erscheint nur in der Menüleiste. Wer vorher „Bei Anmeldung starten“ mit einer anderen Kopie (z. B. aus `target/release`) aktiviert hatte, schaltet es einmal aus und wieder ein, damit der Autostart auf die App in „Programme“ zeigt.
- **Windows**: `BusyLight-<version>-setup.exe` ausführen. Der Installer ist nicht signiert, SmartScreen will deshalb „Weitere Informationen“ → „Trotzdem ausführen“. Installiert wird nach `C:\Programme\Busy Light` mit Startmenü-Eintrag und Deinstallation über „Apps & Features“. Den Autostart schaltet die App selbst („Bei Anmeldung starten“), das Deinstallieren entfernt ihn wieder. Die Einstellungen bleiben erhalten.
- **Linux**: `sudo apt install ./busylight_<version>_amd64.deb` (zieht GTK, libxdo, AppIndicator und `pulseaudio-utils` mit). Danach den Benutzer in die Gruppe `dialout` aufnehmen, sonst darf die App die Lampe nicht öffnen:

  ```sh
  sudo usermod -aG dialout "$USER"   # danach ab- und wieder anmelden
  ```

  Auf Arch/Manjaro heißt die Gruppe `uucp`. Prüfen lässt sich der Zugriff mit `ls -l /dev/ttyACM*`. Die App steht danach im Anwendungsmenü als „Busy Light“.

## Meeting-Apps

Voreingestellt sind Zoom, Teams, Webex, Slack, Discord, FaceTime, Skype, GoToMeeting, Chime, RingCentral, BlueJeans, Jitsi, WhatsApp, Signal und Telegram. Außerdem stehen die gängigen Browser drin (Chrome, Firefox, Safari, Edge, Arc, Brave, Vivaldi, Opera), weil Google Meet, Teams und Zoom im Browser über den Browser-Prozess aufnehmen. Nachteil: Diktieren auf einer Webseite schaltet dann auch auf Rot. Wer das nicht will, nimmt die Browser aus der Liste.

Ein Eintrag passt, wenn er als Teil im App-Namen oder in der Kennung vorkommt (Groß-/Kleinschreibung egal): `zoom` trifft `zoom.us` und `us.zoom.xos`. Die Kennung ist unter macOS die Bundle-ID, unter Windows der Registry-Schlüssel (Paketname oder Programmpfad), unter Linux Programmname und App-ID.

```toml
only_meeting_apps = true
meeting_apps = ["zoom", "teams", "webex", "chrome"]
```

Kann das System nicht sagen, welche App aufnimmt (macOS vor Version 14), zählt das Mikrofon immer als Meeting.

Welche App unter welchem Namen gerade aufnimmt, zeigt auch die Kommandozeile:

```bash
busylight --mic
```

## So funktioniert die Mikrofon-Erkennung

Abgefragt wird jede Sekunde.

- **macOS**: Ab macOS 14 liest die App über CoreAudio die Liste der Audio-Prozesse (`kAudioHardwarePropertyProcessObjectList`) und nimmt die, bei denen `kAudioProcessPropertyIsRunningInput` gesetzt ist. PID und Bundle-ID verraten die App. Auf älteren Systemen fragt sie nur jedes Eingabegerät nach `kAudioDevicePropertyDeviceIsRunningSomewhere` und kennt die App nicht. Sie liest in beiden Fällen keine Audiodaten. Deshalb ist **keine Mikrofon-Berechtigung nötig**, und es erscheint keine Abfrage. Grenze: Manche Programme halten das Eingabegerät dauerhaft offen (z. B. manche Audio-Tools oder virtuelle Geräte wie Loopback). Dann bleibt der Status „aktiv“.
- **Windows**: Die App liest den Datenschutz-Speicher `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone`, sowohl Store-Apps als auch `NonPackaged` (klassische Programme). Ein Eintrag mit `LastUsedTimeStart ≠ 0` und `LastUsedTimeStop = 0` heißt: Das Mikrofon wird gerade benutzt. Grenzen: Erfasst wird nur, was Windows dort protokolliert. Ist der Mikrofonzugriff in den Datenschutzeinstellungen für Desktop-Apps abgeschaltet oder greift ein Treiber direkt zu, sieht die App nichts. Stürzt ein Programm ab, kann ein Eintrag hängen bleiben, bis es neu gestartet wird.
- **Linux**: Die App wertet `pactl list source-outputs` aus und nimmt die aktiven Aufnahme-Streams mit `application.name`, Programmname und App-ID. Pausierte Streams, Monitor-Quellen (Aufnahme vom Ausgang) und Pegelanzeigen von pavucontrol und Co. werden ignoriert. Grenze: Programme, die direkt über ALSA aufnehmen und dabei an PulseAudio/PipeWire vorbeigehen, werden nicht erkannt.
