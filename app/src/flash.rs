//! Firmware aufspielen. Die passende Firmware steckt in der App (build.rs).
//!
//! - RP2040-Zero: in den USB-Bootloader wechseln (Befehl `BOOTLOADER`, bei älterer Firmware
//!   der 1200-Baud-Trick), dann die UF2-Datei auf das Laufwerk `RPI-RP2` kopieren.
//! - XIAO ESP32-C3 und -C5: über das eingebaute USB-Serial/JTAG in den ROM-Bootloader
//!   zurücksetzen und die Images per espflash schreiben. Geht auch bei einem leeren Chip.
//!   Beide melden dieselbe USB-Kennung; welcher Chip es ist, sagt erst der ROM-Bootloader.

use serialport::{FlowControl, UsbPortInfo};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

mod bundle {
    include!(concat!(env!("OUT_DIR"), "/bundle.rs"));
}

const DRIVE_TIMEOUT: Duration = Duration::from_secs(20);
const BOOTLOADER_WAIT: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Board {
    Rp2040Zero,
    /// XIAO ESP32-C3 oder -C5 (gleiche USB-Kennung, der Chip wird beim Flashen erkannt).
    XiaoEsp32,
}

impl Board {
    /// Board anhand der USB-Hersteller-ID (gilt auch für leere Boards).
    pub fn from_vid(vid: u16) -> Option<Board> {
        match vid {
            0x2E8A => Some(Board::Rp2040Zero),
            0x303A => Some(Board::XiaoEsp32),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Board::Rp2040Zero => "RP2040-Zero",
            Board::XiaoEsp32 => "XIAO ESP32",
        }
    }
}

/// Version der eingebetteten Firmware, `None` wenn die App ohne gebaut wurde.
pub fn bundled_version() -> Option<&'static str> {
    bundle::VERSION
}

fn parse_version(v: &str) -> Vec<u32> {
    v.trim()
        .split('.')
        .map(|p| {
            p.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

/// Ist `bundled` neuer als die Version auf dem Gerät?
pub fn is_newer(bundled: &str, device: &str) -> bool {
    parse_version(bundled) > parse_version(device)
}

/// Spielt die passende Firmware auf. `port` ist der serielle Port des Geräts (beim leeren
/// RP2040 im Bootloader gibt es keinen). `full` schreibt beim ESP32 auch Bootloader und
/// Partitionstabelle (nötig bei einem leeren oder fremd programmierten Chip).
pub fn flash(
    board: Board,
    port: Option<&str>,
    usb: Option<UsbPortInfo>,
    full: bool,
) -> Result<(), String> {
    if bundled_version().is_none() {
        return Err("Diese App wurde ohne Firmware gebaut (scripts/bundle-firmware.sh)".into());
    }
    match board {
        Board::Rp2040Zero => flash_rp2040(port),
        Board::XiaoEsp32 => {
            let port = port.ok_or("Kein serieller Port für den ESP32")?;
            flash_esp32(port, usb, full)
        }
    }
}

// ---------------------------------------------------------------- RP2040

fn flash_rp2040(port: Option<&str>) -> Result<(), String> {
    let drive = match find_uf2_drive() {
        Some(d) => d,
        None => {
            let port = port.ok_or("Weder Bootloader-Laufwerk noch serieller Port gefunden")?;
            request_bootloader(port);
            match wait_for_drive(BOOTLOADER_WAIT) {
                Some(d) => d,
                None => {
                    // Firmware ohne BOOTLOADER-Befehl (z. B. 1.0.0) oder fremde Firmware:
                    // der Arduino-Pico-Core startet beim Öffnen mit 1200 Baud den Bootloader.
                    touch_1200(port);
                    wait_for_drive(DRIVE_TIMEOUT)
                        .ok_or("Das Laufwerk RPI-RP2 ist nicht erschienen. BOOT gedrückt halten und das Board neu einstecken.")?
                }
            }
        }
    };
    log!("Kopiere Firmware nach {}", drive.display());
    let target = drive.join("BUSYLIGHT.UF2");
    let mut f = fs::File::create(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    f.write_all(bundle::RP2040_UF2)
        .and_then(|()| f.sync_all())
        .map_err(|e| format!("{}: {e}", target.display()))?;
    // Der RP2040 startet nach dem letzten Block von selbst neu; das Laufwerk verschwindet.
    Ok(())
}

fn request_bootloader(port: &str) {
    match serialport::new(port, 115_200)
        .timeout(Duration::from_millis(300))
        .open()
    {
        Ok(mut p) => {
            let _ = p.write_data_terminal_ready(true);
            let _ = p.write_all(b"BOOTLOADER\n");
            let _ = p.flush();
            thread::sleep(Duration::from_millis(300));
        }
        Err(e) => log!("{port} lässt sich nicht öffnen: {e}"),
    }
}

fn touch_1200(port: &str) {
    if let Ok(mut p) = serialport::new(port, 1200).open() {
        let _ = p.write_data_terminal_ready(false);
        thread::sleep(Duration::from_millis(100));
    }
}

fn wait_for_drive(timeout: Duration) -> Option<PathBuf> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(d) = find_uf2_drive() {
            // kurz warten, bis das System das Laufwerk fertig eingebunden hat
            thread::sleep(Duration::from_millis(500));
            return Some(d);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(250));
    }
}

fn is_rp2040_drive(root: &Path) -> bool {
    fs::read_to_string(root.join("INFO_UF2.TXT")).is_ok_and(|s| s.contains("RPI-RP2"))
}

/// Laufwerk des RP2040-Bootloaders (erkannt an INFO_UF2.TXT), falls eingebunden.
pub fn find_uf2_drive() -> Option<PathBuf> {
    drive_roots().into_iter().find(|r| is_rp2040_drive(r))
}

#[cfg_attr(target_os = "windows", allow(dead_code))]
fn subdirs(dir: impl AsRef<Path>) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|rd| rd.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn drive_roots() -> Vec<PathBuf> {
    subdirs("/Volumes")
}

#[cfg(target_os = "windows")]
fn drive_roots() -> Vec<PathBuf> {
    (b'D'..=b'Z')
        .map(|c| PathBuf::from(format!("{}:\\", c as char)))
        .filter(|p| p.exists())
        .collect()
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn drive_roots() -> Vec<PathBuf> {
    let user = std::env::var("USER").unwrap_or_default();
    let mut roots = subdirs(format!("/media/{user}"));
    roots.extend(subdirs(format!("/run/media/{user}")));
    roots.extend(subdirs("/media"));
    roots
}

// ---------------------------------------------------------------- ESP32-C3 / C5

/// ESP32 über den ROM-Bootloader sauber neu starten, ohne etwas zu schreiben. Ein einfacher Reset
/// über RTS reicht beim C5 nicht: Danach scheitert die PSRAM-Einrichtung und die Firmware hängt.
/// Über den Bootloader-Helfer (wie nach dem Flashen) startet er zuverlässig.
pub fn reboot_esp32(port: &str, usb: Option<UsbPortInfo>) -> Result<(), String> {
    use espflash::connection::{Connection, ResetAfterOperation, ResetBeforeOperation};
    use espflash::flasher::Flasher;

    let serial = serialport::new(port, 115_200)
        .flow_control(FlowControl::None)
        .open_native()
        .map_err(|e| format!("{port}: {e}"))?;
    let usb = usb.unwrap_or(UsbPortInfo {
        vid: 0x303A,
        pid: 0x1001,
        serial_number: None,
        manufacturer: None,
        product: None,
    });
    let conn = Connection::new(
        serial,
        usb,
        ResetAfterOperation::HardReset,
        ResetBeforeOperation::DefaultReset,
        115_200,
    );
    let mut flasher = Flasher::connect(conn, true, false, false, None, None)
        .map_err(|e| format!("Verbindung zum ESP32-Bootloader: {e}"))?;
    let chip = flasher.chip();
    flasher
        .connection()
        .reset_after(true, chip)
        .map_err(|e| format!("Neustart: {e}"))
}

/// Images eines Chips: Bootloader-Adresse, Bootloader, Partitionen, boot_app0, App.
struct EspImages {
    bootloader_addr: u32,
    bootloader: &'static [u8],
    partitions: &'static [u8],
    boot_app0: &'static [u8],
    app: &'static [u8],
}

fn esp_images(chip: espflash::target::Chip) -> Option<EspImages> {
    use espflash::target::Chip;
    match chip {
        Chip::Esp32c3 => Some(EspImages {
            bootloader_addr: 0x0,
            bootloader: bundle::ESP32C3_BOOTLOADER,
            partitions: bundle::ESP32C3_PARTITIONS,
            boot_app0: bundle::ESP32C3_BOOT_APP0,
            app: bundle::ESP32C3_APP,
        }),
        Chip::Esp32c5 => Some(EspImages {
            bootloader_addr: 0x2000,
            bootloader: bundle::ESP32C5_BOOTLOADER,
            partitions: bundle::ESP32C5_PARTITIONS,
            boot_app0: bundle::ESP32C5_BOOT_APP0,
            app: bundle::ESP32C5_APP,
        }),
        _ => None,
    }
}

fn flash_esp32(port: &str, usb: Option<UsbPortInfo>, full: bool) -> Result<(), String> {
    use espflash::connection::{Connection, ResetAfterOperation, ResetBeforeOperation};
    use espflash::flasher::Flasher;
    use espflash::image_format::Segment;
    use espflash::target::DefaultProgressCallback;
    use std::borrow::Cow;

    let serial = serialport::new(port, 115_200)
        .flow_control(FlowControl::None)
        .open_native()
        .map_err(|e| format!("{port}: {e}"))?;
    let usb = usb.unwrap_or(UsbPortInfo {
        vid: 0x303A,
        pid: 0x1001,
        serial_number: None,
        manufacturer: None,
        product: None,
    });
    let conn = Connection::new(
        serial,
        usb,
        ResetAfterOperation::HardReset,
        ResetBeforeOperation::DefaultReset,
        115_200,
    );
    // Chip offen lassen: espflash fragt ihn beim ROM-Bootloader ab.
    let mut flasher = Flasher::connect(conn, true, true, false, None, None)
        .map_err(|e| format!("Verbindung zum ESP32-Bootloader: {e}"))?;
    let chip = flasher.chip();
    let img = esp_images(chip)
        .ok_or_else(|| format!("Chip {chip} wird nicht unterstützt (nur ESP32-C3 und -C5)"))?;
    log!("Erkannter Chip: {chip}");

    let mut images: Vec<(u32, &[u8])> = Vec::new();
    if full {
        images.push((img.bootloader_addr, img.bootloader));
        images.push((0x8000, img.partitions));
    }
    images.push((0xE000, img.boot_app0));
    images.push((0x10000, img.app));
    // Alle Abschnitte in einem Durchgang: Jeder einzelne Schreibvorgang beendet den Flash-Modus
    // mit einem Neustart, danach wäre der Bootloader weg.
    let segments: Vec<Segment> = images
        .into_iter()
        .map(|(addr, data)| {
            log!("Schreibe {} Bytes an 0x{addr:X}", data.len());
            let mut data = data.to_vec();
            // Länge muss ein Vielfaches von 4 sein
            data.resize(data.len().div_ceil(4) * 4, 0xFF);
            Segment {
                addr,
                data: Cow::Owned(data),
            }
        })
        .collect();
    flasher
        .write_bins_to_flash(&segments, &mut DefaultProgressCallback)
        .map_err(|e| format!("Schreiben: {e}"))?;
    flasher
        .connection()
        .reset_after(true, chip)
        .map_err(|e| format!("Neustart: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("1.1.0", "1.0.0"));
        assert!(is_newer("1.10.0", "1.9.3"));
        assert!(!is_newer("1.1.0", "1.1.0"));
        assert!(!is_newer("1.0.9", "1.1.0"));
        assert!(is_newer("1.1.0", ""));
    }

    #[test]
    fn boards_by_vid() {
        assert_eq!(Board::from_vid(0x2E8A), Some(Board::Rp2040Zero));
        assert_eq!(Board::from_vid(0x303A), Some(Board::XiaoEsp32));
        assert_eq!(Board::from_vid(0x1234), None);
    }

    #[test]
    fn bundle_is_embedded() {
        // Der Build dieser Tests läuft mit gebündelter Firmware (app/firmware/).
        if let Some(v) = bundled_version() {
            assert!(!v.is_empty());
            assert!(bundle::RP2040_UF2.len() > 512);
            assert_eq!(&bundle::RP2040_UF2[..4], b"UF2\n");
            assert_eq!(bundle::ESP32C3_BOOTLOADER[0], 0xE9); // ESP-Image-Magic
            assert_eq!(bundle::ESP32C3_APP[0], 0xE9);
            assert_eq!(bundle::ESP32C5_BOOTLOADER[0], 0xE9);
            assert_eq!(bundle::ESP32C5_APP[0], 0xE9);
            // Chip-ID im Image-Header (Byte 12-13): C3 = 5, C5 = 23
            assert_eq!(
                u16::from_le_bytes([bundle::ESP32C3_APP[12], bundle::ESP32C3_APP[13]]),
                5
            );
            assert_eq!(
                u16::from_le_bytes([bundle::ESP32C5_APP[12], bundle::ESP32C5_APP[13]]),
                23
            );
        }
    }
}
