//! Geräte-Thread: findet das Busy Light, hält die Verbindung, sendet Heartbeats.

use crate::flash::{self, Board};
use crate::protocol::{parse_response, Command, Effect, LightState, Response};
use serialport::{ClearBuffer, SerialPort, SerialPortType, UsbPortInfo};
use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

const HEARTBEAT: Duration = Duration::from_secs(10);
const SCAN_INTERVAL: Duration = Duration::from_secs(2);
const PRESENCE_INTERVAL: Duration = Duration::from_secs(2);
const PROBE_BACKOFF: Duration = Duration::from_secs(15);
const REPLY_TIMEOUT: Duration = Duration::from_millis(500);
const PROBE_TIMEOUT: Duration = Duration::from_millis(1200);
const WATCHDOG_SECS: u32 = 30;
const MAX_MISSED_REPLIES: u8 = 3;
/// So oft muss PING an einem Board-Port scheitern, bevor die App anbietet, Firmware aufzuspielen
/// (einmal kann auch ein gerade startendes Busy Light sein).
const OFFER_AFTER_FAILED_PROBES: u8 = 2;
const ESP32_BOOT_WAIT: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desired {
    pub state: LightState,
    pub effect: Effect,
    pub bright: u8,
    pub count: u8,
}

/// Firmware aufspielen. `port` fehlt beim leeren RP2040 (nur Bootloader-Laufwerk).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlashRequest {
    pub board: Board,
    pub port: Option<String>,
    /// ESP32-C3: auch Bootloader und Partitionstabelle schreiben (leerer/fremder Chip).
    pub full: bool,
}

pub enum DeviceCmd {
    Apply(Desired),
    Flash(FlashRequest),
    /// `STATE off` senden, dann über den Sender quittieren und Thread beenden.
    Quit(Sender<()>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceStatus {
    Connected {
        port: String,
        version: String,
        board: Option<Board>,
    },
    Flashing(Board),
    Disconnected,
}

pub enum DeviceEvent {
    Status(DeviceStatus),
    /// Board ohne Busy-Light-Firmware gefunden: Nutzer fragen, ob geflasht werden soll.
    Offer(FlashRequest),
    FlashDone(Board, Result<(), String>),
}

#[derive(Clone, Debug, Default)]
pub struct PortOptions {
    pub fixed_port: Option<String>,
    pub probe_all: bool,
}

struct Conn {
    port: Box<dyn SerialPort>,
    name: String,
    board: Option<Board>,
    buf: Vec<u8>,
    missed: u8,
}

impl Conn {
    fn open(name: &str, board: Option<Board>) -> io::Result<Conn> {
        let mut port = serialport::new(name, 115_200)
            .timeout(Duration::from_millis(50))
            .open()?;
        // Viele CDC-Stacks (TinyUSB, Arduino) senden erst, wenn DTR gesetzt ist.
        let _ = port.write_data_terminal_ready(true);
        Ok(Conn {
            port,
            name: name.to_string(),
            board,
            buf: Vec::new(),
            missed: 0,
        })
    }

    fn write_line(&mut self, cmd: Command) -> io::Result<()> {
        self.port.write_all(cmd.to_line().as_bytes())?;
        self.port.flush()
    }

    fn read_line(&mut self, timeout: Duration) -> io::Result<Option<String>> {
        let deadline = Instant::now() + timeout;
        loop {
            while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
                let raw: Vec<u8> = self.buf.drain(..=pos).collect();
                let line = String::from_utf8_lossy(&raw).trim().to_string();
                if !line.is_empty() {
                    return Ok(Some(line));
                }
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            let mut tmp = [0u8; 256];
            match self.port.read(&mut tmp) {
                Ok(n) => self.buf.extend_from_slice(&tmp[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) => {}
                Err(e) => return Err(e),
            }
            if self.buf.len() > 4096 {
                self.buf.clear();
            }
        }
    }

    /// Sendet einen Befehl und wartet auf die Antwortzeile. Mehrere fehlende
    /// Antworten hintereinander gelten als Verbindungsabbruch.
    fn send(&mut self, cmd: Command) -> io::Result<Option<Response>> {
        self.write_line(cmd)?;
        match self.read_line(REPLY_TIMEOUT)? {
            Some(line) => {
                self.missed = 0;
                let resp = parse_response(&line);
                match &resp {
                    Response::Err(reason) => {
                        log!(
                            "Gerät meldet Fehler auf {:?}: {reason}",
                            cmd.to_line().trim()
                        )
                    }
                    Response::Other(text) => log!("Unerwartete Antwort: {text}"),
                    _ => {}
                }
                Ok(Some(resp))
            }
            None => {
                self.missed += 1;
                if self.missed >= MAX_MISSED_REPLIES {
                    Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "Gerät antwortet nicht",
                    ))
                } else {
                    Ok(None)
                }
            }
        }
    }
}

/// Öffnet den Port und prüft per PING, ob dort ein Busy Light antwortet.
fn probe(name: &str, board: Option<Board>) -> Option<(Conn, String)> {
    let mut conn = Conn::open(name, board).ok()?;
    thread::sleep(Duration::from_millis(50));
    let _ = conn.port.clear(ClearBuffer::Input);
    conn.write_line(Command::Ping).ok()?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        // Zeilen vor dem PONG (z. B. Boot-Ausgaben) werden übersprungen.
        let line = conn.read_line(remaining).ok()??;
        if let Response::Pong { version } = parse_response(&line) {
            return Some((conn, version));
        }
    }
    None
}

/// Alle USB-Seriell-Ports mit Hersteller-Info (macOS: nur /dev/cu.*).
pub fn usb_ports() -> Vec<(String, UsbPortInfo)> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| match p.port_type {
            SerialPortType::UsbPort(info) => Some((p.port_name, info)),
            _ => None,
        })
        // macOS listet jedes Gerät als /dev/tty.* und /dev/cu.*; cu.* ist richtig.
        .filter(|(name, _)| !(cfg!(target_os = "macos") && name.starts_with("/dev/tty.")))
        .collect()
}

fn usb_info(port: &str) -> Option<UsbPortInfo> {
    usb_ports()
        .into_iter()
        .find(|(n, _)| n == port)
        .map(|(_, i)| i)
}

/// Zu prüfende Ports mit erkanntem Board, unterstützte Boards zuerst.
fn candidate_ports(opts: &PortOptions) -> Vec<(String, Option<Board>)> {
    if let Some(p) = &opts.fixed_port {
        let board = usb_info(p).and_then(|i| Board::from_vid(i.vid));
        return vec![(p.clone(), board)];
    }
    let mut ports: Vec<(String, Option<Board>)> = usb_ports()
        .into_iter()
        .map(|(name, info)| (name, Board::from_vid(info.vid)))
        .filter(|(_, board)| board.is_some() || opts.probe_all)
        .collect();
    ports.sort_by_key(|(_, board)| board.is_none());
    ports.dedup_by(|a, b| a.0 == b.0);
    ports
}

fn port_present(name: &str) -> bool {
    match serialport::available_ports() {
        Ok(ports) => ports.iter().any(|p| p.port_name == name),
        Err(_) => true,
    }
}

/// Merkt sich gescheiterte Ports (Pause bis zum nächsten Versuch) und bietet Boards ohne
/// Busy-Light-Firmware einmal zum Flashen an.
#[derive(Default)]
struct Scan {
    failed: HashMap<String, Instant>,
    fail_count: HashMap<String, u8>,
    offered: HashSet<String>,
    rp2040_drive_offered: bool,
}

impl Scan {
    /// Ports, die verschwunden sind, vergessen (beim Wiedereinstecken neu anbieten).
    fn forget_missing(&mut self, present: &[(String, Option<Board>)]) {
        let has = |n: &String| present.iter().any(|(p, _)| p == n);
        self.fail_count.retain(|n, _| has(n));
        self.offered.retain(|n| has(n));
    }

    fn reset_port(&mut self, port: &str) {
        self.failed.remove(port);
        self.fail_count.remove(port);
        self.offered.insert(port.to_string());
    }
}

fn find_device(
    opts: &PortOptions,
    scan: &mut Scan,
    offers: &mut Vec<FlashRequest>,
) -> Option<(Conn, String)> {
    scan.failed.retain(|_, t| t.elapsed() < PROBE_BACKOFF);
    let ports = candidate_ports(opts);
    scan.forget_missing(&ports);
    for (name, board) in ports {
        if scan.failed.contains_key(&name) {
            continue;
        }
        match probe(&name, board) {
            Some(found) => {
                scan.fail_count.remove(&name);
                return Some(found);
            }
            None => {
                scan.failed.insert(name.clone(), Instant::now());
                let count = scan.fail_count.entry(name.clone()).or_insert(0);
                *count = count.saturating_add(1);
                // Erste fehlende Antwort eines ESP32: über den ROM-Bootloader neu starten (ein
                // einfacher Reset reicht beim C5 nicht, siehe flash::reboot_esp32). Bis zum nächsten
                // Versuch (PROBE_BACKOFF) ist er längst hochgefahren.
                if *count == 1 && board == Some(Board::XiaoEsp32) {
                    match flash::reboot_esp32(&name, usb_info(&name)) {
                        Ok(()) => {
                            log!("{name}: ESP32 antwortet nicht, über den Bootloader neu gestartet")
                        }
                        Err(e) => log!("{name}: Neustart nicht möglich: {e}"),
                    }
                }
                if let Some(board) = board {
                    if *count >= OFFER_AFTER_FAILED_PROBES && scan.offered.insert(name.clone()) {
                        offers.push(FlashRequest {
                            board,
                            port: Some(name),
                            full: true,
                        });
                    }
                }
            }
        }
    }
    None
}

/// Firmware aufspielen und das Ergebnis melden.
fn do_flash(req: &FlashRequest, scan: &mut Scan, notify: &impl Fn(DeviceEvent)) {
    notify(DeviceEvent::Status(DeviceStatus::Flashing(req.board)));
    log!(
        "Spiele Firmware {} auf {} ({}) auf",
        flash::bundled_version().unwrap_or("?"),
        req.board.label(),
        req.port.as_deref().unwrap_or("Bootloader-Laufwerk")
    );
    let usb = req.port.as_deref().and_then(usb_info);
    let result = flash::flash(req.board, req.port.as_deref(), usb, req.full);
    match &result {
        Ok(()) => log!("Firmware aufgespielt"),
        Err(e) => log!("Flashen fehlgeschlagen: {e}"),
    }
    if let Some(p) = &req.port {
        scan.reset_port(p);
    }
    // Das Bootloader-Laufwerk kann nach dem Kopieren noch kurz eingebunden sein.
    scan.rp2040_drive_offered = true;
    notify(DeviceEvent::FlashDone(req.board, result));
    notify(DeviceEvent::Status(DeviceStatus::Disconnected));
    // Neustart abwarten, bevor wieder gesucht wird. Beim ESP32 länger: Wird der Port in den ersten
    // Sekunden nach dem Reset geöffnet, kann er im ROM-Bootloader hängen bleiben.
    thread::sleep(match req.board {
        Board::XiaoEsp32 => ESP32_BOOT_WAIT,
        Board::Rp2040Zero => Duration::from_secs(2),
    });
}

fn send_state(c: &mut Conn, d: &Desired) -> io::Result<()> {
    c.send(Command::State(d.state))?;
    c.send(Command::Effect(d.effect))?;
    Ok(())
}

fn apply_all(c: &mut Conn, d: &Desired) -> io::Result<()> {
    c.send(Command::Timeout(WATCHDOG_SECS))?;
    c.send(Command::Count(d.count))?;
    c.send(Command::Bright(d.bright))?;
    send_state(c, d)
}

fn apply_diff(c: &mut Conn, old: &Desired, new: &Desired) -> io::Result<()> {
    if old.count != new.count {
        c.send(Command::Count(new.count))?;
    }
    if old.bright != new.bright {
        c.send(Command::Bright(new.bright))?;
    }
    if old.state != new.state || old.effect != new.effect {
        send_state(c, new)?;
    }
    Ok(())
}

pub fn run(
    rx: Receiver<DeviceCmd>,
    mut desired: Desired,
    opts: PortOptions,
    notify: impl Fn(DeviceEvent),
) {
    let mut conn: Option<Conn> = None;
    let mut scan = Scan::default();
    let mut auto_updated: HashSet<String> = HashSet::new();
    let mut last_scan: Option<Instant> = None;
    let mut last_heartbeat = Instant::now();
    let mut last_presence = Instant::now();

    loop {
        let scan_due = match last_scan {
            None => true,
            Some(t) => t.elapsed() >= SCAN_INTERVAL,
        };
        if conn.is_none() && scan_due {
            last_scan = Some(Instant::now());

            // Leerer RP2040 (oder BOOT beim Einstecken gedrückt): nur das Bootloader-Laufwerk ist da.
            match flash::find_uf2_drive() {
                Some(_) if !scan.rp2040_drive_offered => {
                    scan.rp2040_drive_offered = true;
                    notify(DeviceEvent::Offer(FlashRequest {
                        board: Board::Rp2040Zero,
                        port: None,
                        full: true,
                    }));
                }
                Some(_) => {}
                None => scan.rp2040_drive_offered = false,
            }

            let mut offers = Vec::new();
            let found = find_device(&opts, &mut scan, &mut offers);
            for offer in offers {
                notify(DeviceEvent::Offer(offer));
            }
            if let Some((mut c, version)) = found {
                // Ältere Busy-Light-Firmware: einmal pro Port und App-Lauf automatisch aktualisieren.
                let update = match (c.board, flash::bundled_version()) {
                    (Some(board), Some(bundled))
                        if flash::is_newer(bundled, &version)
                            && auto_updated.insert(c.name.clone()) =>
                    {
                        Some(FlashRequest {
                            board,
                            port: Some(c.name.clone()),
                            full: false,
                        })
                    }
                    _ => None,
                };
                if let Some(req) = update {
                    log!("Firmware {version} auf {} ist veraltet", c.name);
                    drop(c);
                    do_flash(&req, &mut scan, &notify);
                    last_scan = None;
                    continue;
                }
                match apply_all(&mut c, &desired) {
                    Ok(()) => {
                        log!("Verbunden mit {} (Firmware {version})", c.name);
                        notify(DeviceEvent::Status(DeviceStatus::Connected {
                            port: c.name.clone(),
                            version,
                            board: c.board,
                        }));
                        last_heartbeat = Instant::now();
                        last_presence = Instant::now();
                        conn = Some(c);
                    }
                    Err(e) => log!("Initialisierung von {} fehlgeschlagen: {e}", c.name),
                }
            }
        }

        let mut lost = false;
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(DeviceCmd::Apply(new)) => {
                if let Some(c) = conn.as_mut() {
                    match apply_diff(c, &desired, &new) {
                        Ok(()) => last_heartbeat = Instant::now(),
                        Err(e) => {
                            log!("Senden fehlgeschlagen: {e}");
                            lost = true;
                        }
                    }
                }
                desired = new;
            }
            Ok(DeviceCmd::Flash(req)) => {
                // Eigene Verbindung zuerst schließen, der Port wird exklusiv gebraucht.
                conn = None;
                do_flash(&req, &mut scan, &notify);
                last_scan = None;
                continue;
            }
            Ok(DeviceCmd::Quit(ack)) => {
                if let Some(c) = conn.as_mut() {
                    let _ = c.send(Command::State(LightState::Off));
                }
                let _ = ack.send(());
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        if let Some(c) = conn.as_mut() {
            if !lost && last_presence.elapsed() >= PRESENCE_INTERVAL {
                last_presence = Instant::now();
                lost = !port_present(&c.name);
            }
            if !lost && last_heartbeat.elapsed() >= HEARTBEAT {
                last_heartbeat = Instant::now();
                if let Err(e) = send_state(c, &desired) {
                    log!("Heartbeat fehlgeschlagen: {e}");
                    lost = true;
                }
            }
        }
        if lost && conn.take().is_some() {
            log!("Verbindung verloren");
            notify(DeviceEvent::Status(DeviceStatus::Disconnected));
        }
    }
}
