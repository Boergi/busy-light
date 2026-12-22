//! Erkennung, ob der Bildschirm gerade gesperrt ist.
//!
//! Kann das System es nicht sagen, gilt der Bildschirm als nicht gesperrt: Eine
//! fehlgeschlagene Abfrage darf die Lampe nie auf "abwesend" schalten.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

pub trait LockDetector: Send {
    /// `Ok(true)` = gesperrt. Ein Fehler zählt beim Aufrufer als "nicht gesperrt".
    fn locked(&mut self) -> Result<bool, String>;
}

#[cfg(target_os = "macos")]
pub fn detector() -> Box<dyn LockDetector> {
    Box::new(macos::SessionDetector)
}

#[cfg(target_os = "windows")]
pub fn detector() -> Box<dyn LockDetector> {
    Box::new(windows::InputDesktopDetector)
}

#[cfg(target_os = "linux")]
pub fn detector() -> Box<dyn LockDetector> {
    Box::new(linux::LoginctlDetector::default())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn detector() -> Box<dyn LockDetector> {
    struct Unsupported;
    impl LockDetector for Unsupported {
        fn locked(&mut self) -> Result<bool, String> {
            Err("Sperr-Erkennung auf diesem OS nicht unterstützt".into())
        }
    }
    Box::new(Unsupported)
}

/// Ausgabe von `loginctl show-session … -p LockedHint` auswerten. Versteht sowohl
/// `LockedHint=yes` als auch nur `yes` (mit `--value`). Alles andere heißt: nicht gesperrt.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_locked_hint(output: &str) -> bool {
    output.lines().map(str::trim).any(|line| {
        let value = line.strip_prefix("LockedHint=").unwrap_or(line);
        value.eq_ignore_ascii_case("yes")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_hint() {
        assert!(parse_locked_hint("LockedHint=yes\n"));
        assert!(parse_locked_hint("yes\n"));
        assert!(!parse_locked_hint("LockedHint=no\n"));
        assert!(!parse_locked_hint(""));
        assert!(!parse_locked_hint(
            "Failed to get session: No such session\n"
        ));
    }
}
