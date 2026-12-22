#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

macro_rules! log {
    ($($arg:tt)*) => { eprintln!("[busylight] {}", format_args!($($arg)*)) };
}

mod config;
mod device;
mod flash;
mod icon;
mod lock;
mod mic;
mod protocol;
mod ui;

use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use config::{Config, Mode};
use device::{Desired, DeviceCmd, DeviceEvent, DeviceStatus, FlashRequest, PortOptions};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use mic::MicUser;
use protocol::{Effect, LightState};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::menu::MenuEvent;
use tray_icon::{TrayIcon, TrayIconBuilder};
use ui::{Action, Ui};

const MIC_POLL: Duration = Duration::from_secs(1);

enum UserEvent {
    Menu(MenuEvent),
    HotKey(GlobalHotKeyEvent),
    Mic(Vec<MicUser>),
    Locked(bool),
    ConfigChanged,
    Device(DeviceEvent),
}

struct App {
    cfg: Config,
    mic_users: Vec<MicUser>,
    screen_locked: bool,
    device: DeviceStatus,
    ui: Ui,
    tray: Option<TrayIcon>,
    tray_state: Option<LightState>,
    dev_tx: Sender<DeviceCmd>,
    autolaunch: Option<AutoLaunch>,
    autostart_on: bool,
    hotkey_id: Option<u32>,
    _hotkeys: Option<GlobalHotKeyManager>,
}

impl App {
    /// Nimmt eine App auf, die laut Einstellung "beschäftigt" auslöst?
    fn mic_active(&self) -> bool {
        self.mic_users
            .iter()
            .any(|u| mic::triggers(u, self.cfg.only_meeting_apps, &self.cfg.meeting_apps))
    }

    fn effective_state(&self) -> LightState {
        resolve_state(
            self.cfg.mode,
            self.mic_active(),
            self.cfg.away_when_locked && self.screen_locked,
            self.cfg.idle_state,
        )
    }

    fn desired(&self) -> Desired {
        let state = self.effective_state();
        Desired {
            state,
            effect: if state == LightState::Busy {
                self.cfg.busy_effect
            } else {
                Effect::Solid
            },
            bright: self.cfg.brightness,
            count: self.cfg.led_count,
        }
    }

    fn create_tray(&mut self) {
        let state = self.effective_state();
        match TrayIconBuilder::new()
            .with_menu(Box::new(self.ui.menu.clone()))
            .with_icon(icon::for_state(state))
            .with_tooltip("Busy Light")
            .build()
        {
            Ok(tray) => {
                self.tray = Some(tray);
                self.tray_state = Some(state);
            }
            Err(e) => log!("Tray-Icon konnte nicht erstellt werden: {e}"),
        }
        self.refresh();
    }

    /// Zustand ans Gerät schicken und Tray/Menü aktualisieren.
    fn refresh(&mut self) {
        let _ = self.dev_tx.send(DeviceCmd::Apply(self.desired()));
        self.ui.sync(
            &self.cfg,
            &self.mic_users,
            self.screen_locked,
            &self.device,
            self.autostart_on,
        );

        let state = self.effective_state();
        if let Some(tray) = &self.tray {
            if self.tray_state != Some(state) {
                if let Err(e) = tray.set_icon(Some(icon::for_state(state))) {
                    log!("Icon setzen fehlgeschlagen: {e}");
                }
                self.tray_state = Some(state);
            }
            let device = match self.device {
                DeviceStatus::Connected { .. } => "verbunden",
                DeviceStatus::Flashing(_) => "Firmware wird aufgespielt",
                DeviceStatus::Disconnected => "kein Gerät",
            };
            let _ = tray.set_tooltip(Some(format!(
                "Busy Light – {} · {} · {device}",
                state_label(state),
                ui::mode_label(self.cfg.mode)
            )));
        }
    }

    /// Gibt `true` zurück, wenn die App beendet werden soll.
    fn handle_action(&mut self, action: Action) -> bool {
        match action {
            Action::Mode(m) => self.cfg.mode = m,
            Action::Count(c) => self.cfg.led_count = c,
            Action::Bright(b) => self.cfg.brightness = b,
            Action::BusyEffect(e) => self.cfg.busy_effect = e,
            Action::Idle(s) => self.cfg.idle_state = s,
            Action::ToggleAutostart => self.toggle_autostart(),
            Action::ToggleOnlyMeetings => self.cfg.only_meeting_apps = !self.cfg.only_meeting_apps,
            Action::ToggleAwayWhenLocked => self.cfg.away_when_locked = !self.cfg.away_when_locked,
            Action::AddMeetingApp => {
                if let Some(u) = mic::candidate(&self.mic_users, &self.cfg.meeting_apps) {
                    log!("Meeting-App eingetragen: {}", u.pattern());
                    self.cfg.meeting_apps.push(u.pattern());
                }
            }
            Action::Reflash => {
                if let DeviceStatus::Connected {
                    port,
                    board: Some(board),
                    ..
                } = &self.device
                {
                    let req = FlashRequest {
                        board: *board,
                        port: Some(port.clone()),
                        full: false,
                    };
                    let _ = self.dev_tx.send(DeviceCmd::Flash(req));
                }
                return false;
            }
            Action::EditMeetingApps => {
                self.cfg.save();
                open_config();
            }
            Action::Quit => return true,
        }
        self.cfg.save();
        self.refresh();
        false
    }

    fn toggle_busy(&mut self) {
        let next = if self.cfg.mode == Mode::Busy {
            Mode::Auto
        } else {
            Mode::Busy
        };
        self.handle_action(Action::Mode(next));
    }

    fn toggle_autostart(&mut self) {
        let Some(al) = &self.autolaunch else {
            log!("Autostart nicht verfügbar");
            return;
        };
        let result = if self.autostart_on {
            al.disable()
        } else {
            al.enable()
        };
        match result {
            Ok(()) => self.autostart_on = !self.autostart_on,
            Err(e) => log!("Autostart ändern fehlgeschlagen: {e}"),
        }
    }

    fn shutdown(&mut self) {
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.dev_tx.send(DeviceCmd::Quit(ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(Duration::from_millis(1500));
        }
        self.tray = None;
    }
}

/// Auto-Modus: Meeting-App am Mikrofon → beschäftigt, sonst gesperrter Bildschirm →
/// abwesend, sonst `idle`. Das Mikrofon gewinnt, weil man auch bei gesperrtem Bildschirm
/// telefonieren kann. Manuelle Modi gelten immer.
fn resolve_state(mode: Mode, mic_active: bool, away: bool, idle: LightState) -> LightState {
    match mode {
        Mode::Auto if mic_active => LightState::Busy,
        Mode::Auto if away => LightState::Away,
        Mode::Auto => idle,
        Mode::Busy => LightState::Busy,
        Mode::Free => LightState::Free,
        Mode::Away => LightState::Away,
        Mode::Off => LightState::Off,
    }
}

/// Board ohne Busy-Light-Firmware: nachfragen, bevor etwas überschrieben wird.
fn ask_flash(req: &FlashRequest) -> bool {
    let Some(version) = flash::bundled_version() else {
        return false;
    };
    let place = match &req.port {
        Some(port) => format!("an {port}"),
        None => "im Bootloader-Modus (Laufwerk RPI-RP2)".to_string(),
    };
    let text = format!(
        "Ein {} {place} hat keine Busy-Light-Firmware.\n\nBusy-Light-Firmware {version} aufspielen? Was bisher auf dem Board ist, wird überschrieben.",
        req.board.label()
    );
    rfd::MessageDialog::new()
        .set_title("Busy Light")
        .set_description(text)
        .set_level(rfd::MessageLevel::Info)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

fn show_flash_error(board: flash::Board, error: &str) {
    rfd::MessageDialog::new()
        .set_title("Busy Light")
        .set_description(format!(
            "Firmware für {} konnte nicht aufgespielt werden:\n\n{error}",
            board.label()
        ))
        .set_level(rfd::MessageLevel::Error)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// Konfigurationsdatei im Texteditor öffnen. Änderungen werden beim Speichern übernommen.
fn open_config() {
    let Some(path) = config::path() else { return };
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .arg("-t")
        .arg(&path)
        .spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("notepad").arg(&path).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result = std::process::Command::new("xdg-open").arg(&path).spawn();
    if let Err(e) = result {
        log!("{} konnte nicht geöffnet werden: {e}", path.display());
    }
}

fn state_label(state: LightState) -> &'static str {
    match state {
        LightState::Busy => "Beschäftigt",
        LightState::Free => "Frei",
        LightState::Away => "Abwesend",
        LightState::Off => "Aus",
    }
}

fn make_autolaunch() -> Option<AutoLaunch> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.to_str()?;
    let mut builder = AutoLaunchBuilder::new();
    builder.set_app_name("BusyLight").set_app_path(path);
    #[cfg(target_os = "macos")]
    builder.set_use_launch_agent(true);
    match builder.build() {
        Ok(al) => Some(al),
        Err(e) => {
            log!("Autostart nicht verfügbar: {e}");
            None
        }
    }
}

fn register_hotkey() -> (
    Option<GlobalHotKeyManager>,
    Option<u32>,
    Option<&'static str>,
) {
    #[cfg(target_os = "macos")]
    let (mods, label) = (Modifiers::META | Modifiers::ALT, "⌘⌥B");
    #[cfg(not(target_os = "macos"))]
    let (mods, label) = (Modifiers::CONTROL | Modifiers::ALT, "Strg+Alt+B");

    let manager = match GlobalHotKeyManager::new() {
        Ok(m) => m,
        Err(e) => {
            log!("Globale Tastenkürzel nicht verfügbar: {e}");
            return (None, None, None);
        }
    };
    let hotkey = HotKey::new(Some(mods), Code::KeyB);
    let id = hotkey.id();
    match manager.register(hotkey) {
        Ok(()) => (Some(manager), Some(id), Some(label)),
        Err(e) => {
            log!("Tastenkürzel {label} nicht registrierbar: {e}");
            (Some(manager), None, None)
        }
    }
}

/// `busylight --mic`: zeigt einmal, welche Apps gerade das Mikrofon benutzen und ob sie auslösen.
fn print_mic_users(cfg: &Config) {
    match mic::detector().users() {
        Ok(users) if users.is_empty() => println!("Mikrofon: von keiner App benutzt"),
        Ok(users) => {
            for u in mic::normalize(users) {
                let hit = mic::triggers(&u, cfg.only_meeting_apps, &cfg.meeting_apps);
                let verdict = if hit { "löst aus" } else { "ignoriert" };
                println!("{}  [{}]  → {verdict}", u.label(), u.id);
            }
        }
        Err(e) => println!("Mikrofon-Erkennung: {e}"),
    }
}

/// `busylight --lock`: zeigt einmal, ob der Bildschirm gerade als gesperrt erkannt wird.
fn print_lock_state() {
    match lock::detector().locked() {
        Ok(true) => println!("Bildschirm: gesperrt"),
        Ok(false) => println!("Bildschirm: nicht gesperrt"),
        Err(e) => println!("Sperr-Erkennung: {e} (gilt als nicht gesperrt)"),
    }
}

/// `busylight --send PING "STATE busy" …`: Befehle an das erste Board schicken, Antworten zeigen.
fn cli_send(cmds: &[String]) -> i32 {
    use std::io::{Read, Write};
    let Some((name, _)) = device::usb_ports()
        .into_iter()
        .find(|(_, i)| flash::Board::from_vid(i.vid).is_some())
    else {
        eprintln!("Kein Board gefunden");
        return 1;
    };
    let mut port = match serialport::new(&name, 115_200)
        .timeout(Duration::from_millis(100))
        .open()
    {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{name}: {e}");
            return 1;
        }
    };
    let _ = port.write_data_terminal_ready(true);
    thread::sleep(Duration::from_millis(200));
    for cmd in cmds {
        if let Some(ms) = cmd.strip_prefix("wait=") {
            thread::sleep(Duration::from_millis(ms.parse().unwrap_or(1000)));
            continue;
        }
        if port.write_all(format!("{cmd}\n").as_bytes()).is_err() {
            eprintln!("Schreiben fehlgeschlagen");
            return 1;
        }
        let mut reply = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_millis(800);
        while std::time::Instant::now() < deadline && !reply.contains(&b'\n') {
            let mut buf = [0u8; 128];
            if let Ok(n) = port.read(&mut buf) {
                reply.extend_from_slice(&buf[..n]);
            }
        }
        println!("{cmd:<16} → {}", String::from_utf8_lossy(&reply).trim());
    }
    0
}

/// `busylight --flash [port]`: Firmware auf das erste erkannte Board (oder den Port) spielen.
fn cli_flash(port: Option<&str>, full: bool) -> i32 {
    let ports = device::usb_ports();
    let found = ports.into_iter().find(|(name, info)| {
        port.map_or(flash::Board::from_vid(info.vid).is_some(), |p| p == name)
    });
    let (name, info, board) = match found {
        Some((name, info)) => match flash::Board::from_vid(info.vid) {
            Some(board) => (Some(name), Some(info), board),
            None => {
                eprintln!("{name}: unbekanntes Board (USB-VID {:04X})", info.vid);
                return 1;
            }
        },
        // Leerer RP2040 im Bootloader: nur das Laufwerk RPI-RP2
        None if flash::find_uf2_drive().is_some() => (None, None, flash::Board::Rp2040Zero),
        None => {
            eprintln!("Kein Board gefunden");
            return 1;
        }
    };
    println!(
        "Spiele Firmware {} auf {} ({}) auf …",
        flash::bundled_version().unwrap_or("?"),
        board.label(),
        name.as_deref().unwrap_or("Laufwerk RPI-RP2")
    );
    match flash::flash(board, name.as_deref(), info, full) {
        Ok(()) => {
            println!("Fertig.");
            0
        }
        Err(e) => {
            eprintln!("Fehlgeschlagen: {e}");
            1
        }
    }
}

fn main() {
    let cfg = Config::load();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--reset") {
        // ESP32 normal neu starten (z. B. wenn er im ROM-Bootloader hängt)
        let esp = device::usb_ports()
            .into_iter()
            .find(|(_, info)| flash::Board::from_vid(info.vid) == Some(flash::Board::XiaoEsp32));
        match esp {
            Some((name, info)) => match flash::reboot_esp32(&name, Some(info)) {
                Ok(()) => println!("{name}: neu gestartet"),
                Err(e) => eprintln!("{name}: {e}"),
            },
            None => eprintln!("Kein XIAO ESP32 gefunden"),
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--send") {
        std::process::exit(cli_send(&args[i + 1..]));
    }
    if let Some(i) = args.iter().position(|a| a == "--flash") {
        let update = args.iter().any(|a| a == "--update");
        let port = args
            .get(i + 1)
            .filter(|a| !a.starts_with("--"))
            .map(String::as_str);
        std::process::exit(cli_flash(port, !update));
    }
    if std::env::args().any(|a| a == "--mic") {
        print_mic_users(&cfg);
        return;
    }
    if std::env::args().any(|a| a == "--lock") {
        print_lock_state();
        return;
    }

    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }

    let (hotkeys, hotkey_id, hotkey_label) = if cfg.hotkey {
        register_hotkey()
    } else {
        (None, None, None)
    };

    let ui = match Ui::new(hotkey_label) {
        Ok(ui) => ui,
        Err(e) => {
            log!("Menü konnte nicht erstellt werden: {e}");
            std::process::exit(1);
        }
    };

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e| {
        let _ = proxy.send_event(UserEvent::Menu(e));
    })));
    let proxy = event_loop.create_proxy();
    GlobalHotKeyEvent::set_event_handler(Some(move |e| {
        let _ = proxy.send_event(UserEvent::HotKey(e));
    }));

    // Mikrofon-Thread (fragt auch Bildschirmsperre und Konfigurationsdatei ab)
    let proxy = event_loop.create_proxy();
    thread::spawn(move || {
        let mut detector = mic::detector();
        let mut lock_detector = lock::detector();
        let mut last: Option<Vec<MicUser>> = None;
        let mut last_error: Option<String> = None;
        let mut last_locked = false;
        let mut last_lock_error: Option<String> = None;
        let mut cfg_time = config::modified();
        loop {
            let users = match detector.users() {
                Ok(u) => {
                    last_error = None;
                    mic::normalize(u)
                }
                Err(e) => {
                    if last_error.as_ref() != Some(&e) {
                        log!("Mikrofon-Erkennung: {e}");
                        last_error = Some(e);
                    }
                    Vec::new()
                }
            };
            if last.as_ref() != Some(&users) {
                if !users.is_empty() {
                    let names: Vec<_> = users
                        .iter()
                        .map(|u| format!("{} [{}]", u.label(), u.id))
                        .collect();
                    log!("Mikrofon: {}", names.join(", "));
                }
                last = Some(users.clone());
                if proxy.send_event(UserEvent::Mic(users)).is_err() {
                    return;
                }
            }
            // Fehler zählen als "nicht gesperrt"
            let locked = match lock_detector.locked() {
                Ok(l) => {
                    last_lock_error = None;
                    l
                }
                Err(e) => {
                    if last_lock_error.as_ref() != Some(&e) {
                        log!("Sperr-Erkennung: {e}");
                        last_lock_error = Some(e);
                    }
                    false
                }
            };
            if locked != last_locked {
                log!(
                    "Bildschirm {}",
                    if locked { "gesperrt" } else { "entsperrt" }
                );
                last_locked = locked;
                if proxy.send_event(UserEvent::Locked(locked)).is_err() {
                    return;
                }
            }
            let t = config::modified();
            if t != cfg_time {
                cfg_time = t;
                if proxy.send_event(UserEvent::ConfigChanged).is_err() {
                    return;
                }
            }
            thread::sleep(MIC_POLL);
        }
    });

    let autolaunch = make_autolaunch();
    let autostart_on = autolaunch
        .as_ref()
        .and_then(|a| a.is_enabled().ok())
        .unwrap_or(false);

    let (dev_tx, dev_rx) = mpsc::channel();
    let mut app = App {
        cfg,
        mic_users: Vec::new(),
        screen_locked: false,
        device: DeviceStatus::Disconnected,
        ui,
        tray: None,
        tray_state: None,
        dev_tx,
        autolaunch,
        autostart_on,
        hotkey_id,
        _hotkeys: hotkeys,
    };

    // Geräte-Thread
    let initial = app.desired();
    let opts = PortOptions {
        fixed_port: app.cfg.port.clone(),
        probe_all: app.cfg.probe_all_ports,
    };
    let proxy = event_loop.create_proxy();
    thread::spawn(move || {
        device::run(dev_rx, initial, opts, move |event| {
            let _ = proxy.send_event(UserEvent::Device(event));
        });
    });

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => app.create_tray(),
            Event::UserEvent(UserEvent::Menu(e)) => {
                if let Some(action) = app.ui.action(&e.id) {
                    if app.handle_action(action) {
                        app.shutdown();
                        *control_flow = ControlFlow::Exit;
                    }
                }
            }
            Event::UserEvent(UserEvent::HotKey(e)) => {
                if Some(e.id) == app.hotkey_id && e.state == HotKeyState::Pressed {
                    app.toggle_busy();
                }
            }
            Event::UserEvent(UserEvent::Mic(users)) => {
                app.mic_users = users;
                app.refresh();
            }
            Event::UserEvent(UserEvent::Locked(locked)) => {
                app.screen_locked = locked;
                app.refresh();
            }
            Event::UserEvent(UserEvent::ConfigChanged) => {
                // von Hand bearbeitete Meeting-Liste übernehmen
                let fresh = Config::load();
                app.cfg.meeting_apps = fresh.meeting_apps;
                app.cfg.only_meeting_apps = fresh.only_meeting_apps;
                app.cfg.away_when_locked = fresh.away_when_locked;
                app.refresh();
            }
            Event::UserEvent(UserEvent::Device(DeviceEvent::Status(status))) => {
                app.device = status;
                app.refresh();
            }
            Event::UserEvent(UserEvent::Device(DeviceEvent::Offer(req))) => {
                if ask_flash(&req) {
                    let _ = app.dev_tx.send(DeviceCmd::Flash(req));
                }
            }
            Event::UserEvent(UserEvent::Device(DeviceEvent::FlashDone(board, Err(e)))) => {
                show_flash_error(board, &e);
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_priority_mic_then_lock_then_idle() {
        let free = LightState::Free;
        assert_eq!(
            resolve_state(Mode::Auto, true, true, free),
            LightState::Busy
        );
        assert_eq!(
            resolve_state(Mode::Auto, true, false, free),
            LightState::Busy
        );
        assert_eq!(
            resolve_state(Mode::Auto, false, true, free),
            LightState::Away
        );
        assert_eq!(
            resolve_state(Mode::Auto, false, false, free),
            LightState::Free
        );
        assert_eq!(
            resolve_state(Mode::Auto, false, false, LightState::Off),
            LightState::Off
        );
    }

    #[test]
    fn manual_modes_ignore_mic_and_lock() {
        for (mic, away) in [(false, false), (true, false), (false, true), (true, true)] {
            let s = |m| resolve_state(m, mic, away, LightState::Free);
            assert_eq!(s(Mode::Busy), LightState::Busy);
            assert_eq!(s(Mode::Free), LightState::Free);
            assert_eq!(s(Mode::Away), LightState::Away);
            assert_eq!(s(Mode::Off), LightState::Off);
        }
    }
}
