//! Tray-Menü: Aufbau, Zuordnung von Klicks zu Aktionen und Synchronisierung der Häkchen.

use crate::config::{Config, Mode};
use crate::device::DeviceStatus;
use crate::mic::{self, MicUser};
use crate::protocol::{Effect, LightState};
use tray_icon::menu::{CheckMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu};

// Jede Anzahl von 4 bis 24: wie viele LEDs auf die Wendel passen, hängt von der Streifendichte ab.
pub const LED_COUNTS: &[u8] = &[
    4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 30, 60,
];
pub const BRIGHTNESS: &[(u8, &str)] = &[(64, "25 %"), (128, "50 %"), (191, "75 %"), (255, "100 %")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Mode(Mode),
    Count(u8),
    Bright(u8),
    BusyEffect(Effect),
    Idle(LightState),
    ToggleAutostart,
    ToggleOnlyMeetings,
    ToggleAwayWhenLocked,
    AddMeetingApp,
    EditMeetingApps,
    Reflash,
    Quit,
}

pub struct Ui {
    pub menu: Menu,
    status: MenuItem,
    mic: MenuItem,
    modes: Vec<(Mode, CheckMenuItem)>,
    counts: Vec<(u8, CheckMenuItem)>,
    brights: Vec<(u8, CheckMenuItem)>,
    effects: Vec<(Effect, CheckMenuItem)>,
    idles: Vec<(LightState, CheckMenuItem)>,
    autostart: CheckMenuItem,
    only_meetings: CheckMenuItem,
    away_when_locked: CheckMenuItem,
    add_meeting: MenuItem,
    edit_meetings: MenuItem,
    reflash: MenuItem,
    quit: MenuItem,
}

fn check(text: impl AsRef<str>) -> CheckMenuItem {
    CheckMenuItem::new(text, true, false, None)
}

fn submenu<T: Copy>(
    title: &str,
    items: &[(T, CheckMenuItem)],
) -> Result<Submenu, tray_icon::menu::Error> {
    let sub = Submenu::new(title, true);
    for (_, item) in items {
        sub.append(item)?;
    }
    Ok(sub)
}

pub fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Auto => "Automatisch (Mikrofon)",
        Mode::Busy => "Beschäftigt (rot)",
        Mode::Free => "Frei (grün)",
        Mode::Away => "Abwesend (gelb)",
        Mode::Off => "Aus",
    }
}

impl Ui {
    pub fn new(hotkey_label: Option<&str>) -> Result<Ui, tray_icon::menu::Error> {
        let status = MenuItem::new("Kein Gerät gefunden", false, None);
        let mic = MenuItem::new("Mikrofon: inaktiv", false, None);
        let modes: Vec<_> = [Mode::Auto, Mode::Busy, Mode::Free, Mode::Away, Mode::Off]
            .into_iter()
            .map(|m| (m, check(mode_label(m))))
            .collect();
        let counts: Vec<_> = LED_COUNTS
            .iter()
            .map(|&c| (c, check(format!("{c} LEDs"))))
            .collect();
        let brights: Vec<_> = BRIGHTNESS
            .iter()
            .map(|&(v, label)| (v, check(label)))
            .collect();
        let effects = vec![
            (Effect::Solid, check("Dauerhaft")),
            (Effect::Pulse, check("Pulsierend")),
        ];
        let idles = vec![
            (LightState::Free, check("Frei (grün)")),
            (LightState::Off, check("Aus")),
        ];
        let autostart = check("Bei Anmeldung starten");
        let only_meetings = check("Nur Meeting-Apps schalten auf Beschäftigt");
        let away_when_locked = check("Abwesend, wenn gesperrt");
        let add_meeting = MenuItem::new("Aktuelle App als Meeting-App eintragen", false, None);
        let edit_meetings = MenuItem::new("Liste bearbeiten …", true, None);
        let reflash = MenuItem::new("Firmware aufspielen", false, None);
        let quit = MenuItem::new("Beenden", true, None);

        let menu = Menu::new();
        menu.append(&status)?;
        menu.append(&mic)?;
        menu.append(&PredefinedMenuItem::separator())?;
        for (_, item) in &modes {
            menu.append(item)?;
        }
        if let Some(label) = hotkey_label {
            menu.append(&MenuItem::new(
                format!("Kürzel {label}: Beschäftigt an/aus"),
                false,
                None,
            ))?;
        }
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&submenu("LED-Anzahl", &counts)?)?;
        menu.append(&submenu("Helligkeit", &brights)?)?;
        menu.append(&submenu("Effekt bei Beschäftigt", &effects)?)?;
        menu.append(&submenu("Ohne Mikrofon (Auto)", &idles)?)?;
        let meetings = Submenu::new("Meeting-Apps (Auto)", true);
        meetings.append(&only_meetings)?;
        meetings.append(&add_meeting)?;
        meetings.append(&edit_meetings)?;
        menu.append(&meetings)?;
        menu.append(&away_when_locked)?;
        menu.append(&autostart)?;
        menu.append(&reflash)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit)?;

        Ok(Ui {
            menu,
            status,
            mic,
            modes,
            counts,
            brights,
            effects,
            idles,
            autostart,
            only_meetings,
            away_when_locked,
            add_meeting,
            edit_meetings,
            reflash,
            quit,
        })
    }

    pub fn action(&self, id: &MenuId) -> Option<Action> {
        fn find<T: Copy>(items: &[(T, CheckMenuItem)], id: &MenuId) -> Option<T> {
            items.iter().find(|(_, i)| i.id() == id).map(|(v, _)| *v)
        }
        find(&self.modes, id)
            .map(Action::Mode)
            .or_else(|| find(&self.counts, id).map(Action::Count))
            .or_else(|| find(&self.brights, id).map(Action::Bright))
            .or_else(|| find(&self.effects, id).map(Action::BusyEffect))
            .or_else(|| find(&self.idles, id).map(Action::Idle))
            .or_else(|| (self.autostart.id() == id).then_some(Action::ToggleAutostart))
            .or_else(|| (self.only_meetings.id() == id).then_some(Action::ToggleOnlyMeetings))
            .or_else(|| (self.away_when_locked.id() == id).then_some(Action::ToggleAwayWhenLocked))
            .or_else(|| (self.add_meeting.id() == id).then_some(Action::AddMeetingApp))
            .or_else(|| (self.edit_meetings.id() == id).then_some(Action::EditMeetingApps))
            .or_else(|| (self.reflash.id() == id).then_some(Action::Reflash))
            .or_else(|| (self.quit.id() == id).then_some(Action::Quit))
    }

    /// Häkchen und Statuszeilen an den aktuellen Zustand anpassen (Check-Items
    /// schalten sich beim Klick selbst um, das wird hier wieder korrigiert).
    pub fn sync(
        &self,
        cfg: &Config,
        mic_users: &[MicUser],
        screen_locked: bool,
        device: &DeviceStatus,
        autostart: bool,
    ) {
        self.status.set_text(match device {
            DeviceStatus::Connected {
                port,
                version,
                board,
            } => {
                let board = board.map_or("", |b| b.label());
                match (board.is_empty(), version.is_empty()) {
                    (true, true) => format!("Verbunden: {port}"),
                    (true, false) => format!("Verbunden: {port} (FW {version})"),
                    (false, true) => format!("Verbunden: {board} an {port}"),
                    (false, false) => format!("Verbunden: {board} an {port} (FW {version})"),
                }
            }
            DeviceStatus::Flashing(board) => {
                format!("Firmware wird aufgespielt ({}) …", board.label())
            }
            DeviceStatus::Disconnected => "Kein Gerät gefunden".to_string(),
        });
        let reflash_possible = crate::flash::bundled_version()
            .filter(|_| matches!(device, DeviceStatus::Connected { board: Some(_), .. }));
        match reflash_possible {
            Some(v) => {
                self.reflash
                    .set_text(format!("Firmware {v} neu aufspielen"));
                self.reflash.set_enabled(true);
            }
            None => {
                self.reflash.set_text("Firmware aufspielen");
                self.reflash.set_enabled(false);
            }
        }
        let mut mic_line = mic_status(cfg, mic_users);
        if screen_locked {
            mic_line.push_str(" · Bildschirm gesperrt");
        }
        self.mic.set_text(mic_line);
        match mic::candidate(mic_users, &cfg.meeting_apps) {
            Some(u) => {
                self.add_meeting
                    .set_text(format!("„{}“ als Meeting-App eintragen", u.label()));
                self.add_meeting.set_enabled(true);
            }
            None => {
                self.add_meeting
                    .set_text("Aktuelle App als Meeting-App eintragen");
                self.add_meeting.set_enabled(false);
            }
        }
        self.only_meetings.set_checked(cfg.only_meeting_apps);
        self.away_when_locked.set_checked(cfg.away_when_locked);
        fn set<T: PartialEq>(items: &[(T, CheckMenuItem)], current: &T) {
            for (v, item) in items {
                item.set_checked(v == current);
            }
        }
        set(&self.modes, &cfg.mode);
        set(&self.counts, &cfg.led_count);
        set(&self.brights, &cfg.brightness);
        set(&self.effects, &cfg.busy_effect);
        set(&self.idles, &cfg.idle_state);
        self.autostart.set_checked(autostart);
    }
}

/// "Mikrofon: inaktiv" · "Mikrofon: zoom.us" · "Mikrofon: Claude (keine Meeting-App)"
fn mic_status(cfg: &Config, users: &[MicUser]) -> String {
    if users.is_empty() {
        return "Mikrofon: inaktiv".to_string();
    }
    let names = |trig: bool| {
        users
            .iter()
            .filter(|u| mic::triggers(u, cfg.only_meeting_apps, &cfg.meeting_apps) == trig)
            .map(MicUser::label)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (active, ignored) = (names(true), names(false));
    match (active.is_empty(), ignored.is_empty()) {
        (false, true) => format!("Mikrofon: {active}"),
        (true, false) => format!("Mikrofon: {ignored} (keine Meeting-App)"),
        _ => format!("Mikrofon: {active} · ignoriert: {ignored}"),
    }
}
