//! Linux: PulseAudio bzw. PipeWire (über pipewire-pulse) per `pactl` abfragen.

use super::{pactl, MicDetector, MicUser};
use std::process::Command;

fn pactl_cmd(args: &[&str]) -> Result<String, String> {
    let out = Command::new("pactl")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("pactl nicht ausführbar: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "pactl {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub struct PactlDetector;

impl MicDetector for PactlDetector {
    fn users(&mut self) -> Result<Vec<MicUser>, String> {
        let outputs = pactl::parse_source_outputs(&pactl_cmd(&["list", "source-outputs"])?);
        if !outputs.iter().any(pactl::is_candidate) {
            return Ok(Vec::new());
        }
        let monitors = pactl::parse_monitor_sources(&pactl_cmd(&["list", "short", "sources"])?);
        Ok(outputs
            .iter()
            .filter(|o| pactl::is_capture(o, &monitors))
            .map(pactl::user)
            .collect())
    }
}
