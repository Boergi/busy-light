//! Linux: systemd-logind führt pro Sitzung `LockedHint`, das Bildschirmsperren
//! (GNOME, KDE, light-locker, xss-lock …) beim Sperren auf `yes` setzen.
//! Die Sitzung kommt aus `$XDG_SESSION_ID`, sonst aus der grafischen Sitzung des Benutzers.

use super::{parse_locked_hint, LockDetector};
use std::process::Command;

fn loginctl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("loginctl")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("loginctl nicht ausführbar: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "loginctl {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn find_session() -> Result<String, String> {
    if let Some(id) = std::env::var("XDG_SESSION_ID")
        .ok()
        .filter(|s| !s.trim().is_empty())
    {
        return Ok(id.trim().to_string());
    }
    // z. B. per systemd-User-Dienst gestartet: grafische Sitzung des Benutzers nehmen
    let user = std::env::var("USER").map_err(|_| "weder XDG_SESSION_ID noch USER gesetzt")?;
    let id = loginctl(&["show-user", &user, "-p", "Display", "--value"])?;
    let id = id.trim();
    if id.is_empty() {
        return Err(format!("keine grafische Sitzung für {user} gefunden"));
    }
    Ok(id.to_string())
}

#[derive(Default)]
pub struct LoginctlDetector {
    session: Option<String>,
}

impl LockDetector for LoginctlDetector {
    fn locked(&mut self) -> Result<bool, String> {
        let session = match &self.session {
            Some(s) => s.clone(),
            None => {
                let s = find_session()?;
                self.session = Some(s.clone());
                s
            }
        };
        match loginctl(&["show-session", &session, "-p", "LockedHint"]) {
            Ok(out) => Ok(parse_locked_hint(&out)),
            Err(e) => {
                // Sitzung beim nächsten Mal neu suchen (z. B. nach Ab- und Anmelden)
                self.session = None;
                Err(e)
            }
        }
    }
}
