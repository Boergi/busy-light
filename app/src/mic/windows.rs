//! Windows: Der Datenschutz-Speicher von Windows protokolliert pro App, wann sie das
//! Mikrofon zuletzt benutzt hat. `LastUsedTimeStop == 0` (bei gesetztem Start) bedeutet:
//! läuft gerade. Der Schlüsselname verrät die App (Paketname oder Programmpfad mit `#`).

use super::{windows_app_name, MicDetector, MicUser};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const CONSENT_STORE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

fn in_use(key: &RegKey) -> bool {
    let start: u64 = key.get_value("LastUsedTimeStart").unwrap_or(0);
    let stop: u64 = key.get_value("LastUsedTimeStop").unwrap_or(1);
    start != 0 && stop == 0
}

fn children_in_use(parent: &RegKey, out: &mut Vec<MicUser>) {
    for name in parent.enum_keys().filter_map(Result::ok) {
        if name == "NonPackaged" {
            continue;
        }
        if parent.open_subkey(&name).is_ok_and(|key| in_use(&key)) {
            out.push(MicUser {
                name: windows_app_name(&name),
                id: name,
            });
        }
    }
}

pub struct RegistryDetector;

impl MicDetector for RegistryDetector {
    fn users(&mut self) -> Result<Vec<MicUser>, String> {
        let root = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(CONSENT_STORE)
            .map_err(|e| format!("Registry {CONSENT_STORE}: {e}"))?;
        let mut users = Vec::new();
        children_in_use(&root, &mut users);
        if let Ok(np) = root.open_subkey("NonPackaged") {
            children_in_use(&np, &mut users);
        }
        Ok(users)
    }
}
