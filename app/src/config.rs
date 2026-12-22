use crate::protocol::{Effect, LightState, MAX_COUNT, MIN_COUNT};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Auto,
    Busy,
    Free,
    Away,
    Off,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub mode: Mode,
    /// Zustand im Auto-Modus, wenn das Mikrofon nicht aktiv ist (`free` oder `off`).
    pub idle_state: LightState,
    pub busy_effect: Effect,
    pub led_count: u8,
    /// 0–255
    pub brightness: u8,
    /// Globales Tastenkürzel Strg/Cmd+Alt+B registrieren.
    pub hotkey: bool,
    /// Festen Port verwenden statt zu suchen (z. B. "/dev/cu.usbmodem1101" oder "COM5").
    pub port: Option<String>,
    /// Auch USB-Ports mit fremder Vendor-ID per PING prüfen (kann andere Boards resetten).
    pub probe_all_ports: bool,
    /// Auto-Modus: nur Apps aus `meeting_apps` schalten auf beschäftigt (sonst jede App).
    pub only_meeting_apps: bool,
    /// Teil des App-Namens oder der Kennung (Bundle-ID, Programmpfad), Groß-/Kleinschreibung egal.
    pub meeting_apps: Vec<String>,
    /// Auto-Modus: Bei gesperrtem Bildschirm "abwesend" zeigen (außer eine Meeting-App nimmt auf).
    pub away_when_locked: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            mode: Mode::Auto,
            idle_state: LightState::Free,
            busy_effect: Effect::Solid,
            led_count: 8,
            brightness: 128,
            hotkey: true,
            port: None,
            probe_all_ports: false,
            only_meeting_apps: true,
            meeting_apps: crate::mic::DEFAULT_MEETING_APPS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            away_when_locked: true,
        }
    }
}

pub fn path() -> Option<PathBuf> {
    ProjectDirs::from("de", "busylight", "BusyLight").map(|d| d.config_dir().join("config.toml"))
}

/// Änderungszeit der Konfigurationsdatei (zum Nachladen nach Bearbeiten von Hand).
pub fn modified() -> Option<SystemTime> {
    fs::metadata(path()?).ok()?.modified().ok()
}

impl Config {
    pub fn load() -> Config {
        let mut cfg = path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| match toml::from_str::<Config>(&s) {
                Ok(c) => Some(c),
                Err(e) => {
                    log!("Konfiguration fehlerhaft, nutze Defaults: {e}");
                    None
                }
            })
            .unwrap_or_default();
        cfg.led_count = cfg.led_count.clamp(MIN_COUNT, MAX_COUNT);
        if !matches!(cfg.idle_state, LightState::Free | LightState::Off) {
            cfg.idle_state = LightState::Free;
        }
        cfg
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            if let Some(dir) = p.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(&p, toml::to_string_pretty(self)?)?;
            Ok(())
        })();
        if let Err(e) = result {
            log!(
                "Konfiguration konnte nicht gespeichert werden ({}): {e}",
                p.display()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_partial_config() {
        let cfg = Config {
            mode: Mode::Busy,
            busy_effect: Effect::Pulse,
            ..Config::default()
        };
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.mode, Mode::Busy);
        assert_eq!(back.busy_effect, Effect::Pulse);

        let partial: Config = toml::from_str("led_count = 30\nidle_state = \"off\"\n").unwrap();
        assert_eq!(partial.led_count, 30);
        assert_eq!(partial.idle_state, LightState::Off);
        assert_eq!(partial.mode, Mode::Auto);
        assert!(partial.only_meeting_apps);
        assert!(partial.meeting_apps.iter().any(|a| a == "zoom"));
        assert!(partial.away_when_locked);
    }
}
