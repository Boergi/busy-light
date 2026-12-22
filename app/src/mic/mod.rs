//! Erkennung, welche Apps gerade das Mikrofon benutzen.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub mod pactl;
#[cfg(target_os = "windows")]
mod windows;

/// Eine App, die gerade vom Mikrofon aufnimmt.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct MicUser {
    /// Anzeigename, z. B. "zoom.us" oder "Microsoft Teams".
    pub name: String,
    /// Technische Kennung: Bundle-ID (macOS), Registry-Schlüssel (Windows),
    /// Programmname (Linux). Leer, wenn unbekannt.
    pub id: String,
}

impl MicUser {
    /// Das System meldet nur "Mikrofon läuft", aber nicht welche App.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn unknown() -> MicUser {
        MicUser::default()
    }

    pub fn is_unknown(&self) -> bool {
        self.name.is_empty() && self.id.is_empty()
    }

    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            "unbekannte App"
        } else {
            &self.name
        }
    }

    /// Eintrag für die Meeting-Liste: Name ohne Helfer-Zusatz
    /// ("Google Chrome Helper (Renderer)" → "google chrome").
    pub fn pattern(&self) -> String {
        let mut name = self.label().to_lowercase();
        if let Some(i) = name.find(" helper") {
            name.truncate(i);
        }
        if let Some(i) = name.find(" (") {
            name.truncate(i);
        }
        name.strip_suffix(".exe")
            .unwrap_or(&name)
            .trim()
            .to_string()
    }

    /// Passt ein Eintrag der Liste (Teilstring, Groß-/Kleinschreibung egal) auf Name oder Kennung?
    pub fn matches(&self, patterns: &[String]) -> bool {
        let name = self.name.to_lowercase();
        let id = self.id.to_lowercase();
        patterns
            .iter()
            .map(|p| p.trim().to_lowercase())
            .filter(|p| !p.is_empty())
            .any(|p| name.contains(&p) || id.contains(&p))
    }
}

/// Löst diese App "beschäftigt" aus? Mit `only_meetings` nur Apps aus der Liste; eine
/// unbekannte App zählt immer, weil sie eine Meeting-App sein könnte.
pub fn triggers(user: &MicUser, only_meetings: bool, meeting_apps: &[String]) -> bool {
    !only_meetings || user.is_unknown() || user.matches(meeting_apps)
}

/// Erste erkannte App, die nicht in der Liste steht (für "als Meeting-App eintragen").
pub fn candidate<'a>(users: &'a [MicUser], meeting_apps: &[String]) -> Option<&'a MicUser> {
    users
        .iter()
        .find(|u| !u.is_unknown() && !u.matches(meeting_apps) && !u.pattern().is_empty())
}

/// Voreinstellung der Meeting-Liste. Browser stehen drin, weil Google Meet, Teams und
/// Zoom im Browser über den Browser-Prozess aufnehmen.
pub const DEFAULT_MEETING_APPS: &[&str] = &[
    "zoom",
    "teams",
    "webex",
    "slack",
    "discord",
    "facetime",
    "avconferenced",
    "skype",
    "gotomeeting",
    "chime",
    "ringcentral",
    "bluejeans",
    "jitsi",
    "whatsapp",
    "signal",
    "telegram",
    "chrome",
    "firefox",
    "safari",
    "com.apple.webkit",
    "microsoft edge",
    "msedge",
    "thebrowser",
    "brave",
    "vivaldi",
    "opera",
];

pub trait MicDetector: Send {
    /// Alle Apps, die gerade vom Mikrofon aufnehmen (leer = Mikrofon ungenutzt).
    fn users(&mut self) -> Result<Vec<MicUser>, String>;
}

#[cfg(target_os = "macos")]
pub fn detector() -> Box<dyn MicDetector> {
    Box::new(macos::CoreAudioDetector)
}

#[cfg(target_os = "windows")]
pub fn detector() -> Box<dyn MicDetector> {
    Box::new(windows::RegistryDetector)
}

#[cfg(target_os = "linux")]
pub fn detector() -> Box<dyn MicDetector> {
    Box::new(linux::PactlDetector)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn detector() -> Box<dyn MicDetector> {
    struct Unsupported;
    impl MicDetector for Unsupported {
        fn users(&mut self) -> Result<Vec<MicUser>, String> {
            Err("Mikrofon-Erkennung auf diesem OS nicht unterstützt".into())
        }
    }
    Box::new(Unsupported)
}

/// Windows-Registry-Schlüssel → Anzeigename.
/// "C:#Program Files#Zoom#bin#Zoom.exe" → "Zoom", "MSTeams_8wekyb3d8bbwe" → "MSTeams".
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn windows_app_name(key: &str) -> String {
    if key.contains('#') {
        let file = key.rsplit('#').next().unwrap_or(key);
        let lower = file.to_lowercase();
        match lower.strip_suffix(".exe") {
            Some(_) => file[..file.len() - 4].to_string(),
            None => file.to_string(),
        }
    } else {
        key.split('_').next().unwrap_or(key).to_string()
    }
}

/// Doppelte entfernen und sortieren, damit sich die Liste nur bei echten Änderungen ändert.
pub fn normalize(mut users: Vec<MicUser>) -> Vec<MicUser> {
    users.sort();
    users.dedup();
    users
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(name: &str, id: &str) -> MicUser {
        MicUser {
            name: name.into(),
            id: id.into(),
        }
    }

    fn defaults() -> Vec<String> {
        DEFAULT_MEETING_APPS.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn meeting_apps_trigger_others_do_not() {
        let list = defaults();
        assert!(triggers(&user("zoom.us", "us.zoom.xos"), true, &list));
        assert!(triggers(
            &user(
                "Microsoft Teams WebView Helper",
                "com.microsoft.teams2.helper"
            ),
            true,
            &list
        ));
        assert!(triggers(
            &user("Google Chrome Helper", "com.google.Chrome.helper"),
            true,
            &list
        ));
        assert!(triggers(
            &user("Zoom", r"C:#Program Files#Zoom#bin#Zoom.exe"),
            true,
            &list
        ));
        assert!(!triggers(
            &user("Claude Helper", "com.anthropic.claudefordesktop.helper"),
            true,
            &list
        ));
        assert!(!triggers(
            &user("corespeechd", "com.apple.corespeechd"),
            true,
            &list
        ));
    }

    #[test]
    fn unknown_and_any_mode_always_trigger() {
        let list = defaults();
        assert!(triggers(&MicUser::unknown(), true, &list));
        assert!(triggers(&user("Claude Helper", "x"), false, &list));
        assert!(!MicUser::unknown().matches(&["".into(), " ".into()]));
    }

    #[test]
    fn pattern_and_windows_names() {
        assert_eq!(
            user("Google Chrome Helper (Renderer)", "").pattern(),
            "google chrome"
        );
        assert_eq!(user("Zoom.exe", "").pattern(), "zoom");
        assert_eq!(
            windows_app_name(r"C:#Program Files#Zoom#bin#Zoom.exe"),
            "Zoom"
        );
        assert_eq!(windows_app_name("MSTeams_8wekyb3d8bbwe"), "MSTeams");
    }
}
