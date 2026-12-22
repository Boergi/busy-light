//! Serielles Protokoll zur Firmware, siehe `../PROTOCOL.md`.

use serde::{Deserialize, Serialize};

pub const MIN_COUNT: u8 = 1;
pub const MAX_COUNT: u8 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LightState {
    Busy,
    Free,
    Away,
    Off,
}

impl LightState {
    pub fn as_str(self) -> &'static str {
        match self {
            LightState::Busy => "busy",
            LightState::Free => "free",
            LightState::Away => "away",
            LightState::Off => "off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Solid,
    Pulse,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Effect::Solid => "solid",
            Effect::Pulse => "pulse",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Ping,
    State(LightState),
    Effect(Effect),
    Bright(u8),
    Count(u8),
    Timeout(u32),
}

impl Command {
    /// Fertige Zeile inklusive `\n`.
    pub fn to_line(self) -> String {
        match self {
            Command::Ping => "PING\n".to_string(),
            Command::State(s) => format!("STATE {}\n", s.as_str()),
            Command::Effect(e) => format!("EFFECT {}\n", e.as_str()),
            Command::Bright(b) => format!("BRIGHT {b}\n"),
            Command::Count(c) => format!("COUNT {}\n", c.clamp(MIN_COUNT, MAX_COUNT)),
            Command::Timeout(t) => format!("TIMEOUT {t}\n"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    Ok,
    Err(String),
    Pong { version: String },
    Other(String),
}

pub fn parse_response(line: &str) -> Response {
    let line = line.trim();
    let (head, rest) = match line.split_once(char::is_whitespace) {
        Some((h, r)) => (h, r.trim()),
        None => (line, ""),
    };
    if head.eq_ignore_ascii_case("OK") {
        Response::Ok
    } else if head.eq_ignore_ascii_case("ERR") {
        Response::Err(rest.to_string())
    } else if head.eq_ignore_ascii_case("PONG") {
        let (name, version) = match rest.split_once(char::is_whitespace) {
            Some((n, v)) => (n, v.trim()),
            None => (rest, ""),
        };
        if name.eq_ignore_ascii_case("busylight") {
            Response::Pong {
                version: version.to_string(),
            }
        } else {
            Response::Other(line.to_string())
        }
    } else {
        Response::Other(line.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_commands() {
        assert_eq!(Command::Ping.to_line(), "PING\n");
        assert_eq!(Command::State(LightState::Busy).to_line(), "STATE busy\n");
        assert_eq!(Command::State(LightState::Free).to_line(), "STATE free\n");
        assert_eq!(Command::State(LightState::Away).to_line(), "STATE away\n");
        assert_eq!(Command::State(LightState::Off).to_line(), "STATE off\n");
        assert_eq!(Command::Effect(Effect::Pulse).to_line(), "EFFECT pulse\n");
        assert_eq!(Command::Effect(Effect::Solid).to_line(), "EFFECT solid\n");
        assert_eq!(Command::Bright(191).to_line(), "BRIGHT 191\n");
        assert_eq!(Command::Count(12).to_line(), "COUNT 12\n");
        assert_eq!(Command::Timeout(30).to_line(), "TIMEOUT 30\n");
    }

    #[test]
    fn count_is_clamped() {
        assert_eq!(Command::Count(0).to_line(), "COUNT 1\n");
        assert_eq!(Command::Count(200).to_line(), "COUNT 60\n");
    }

    #[test]
    fn parses_responses() {
        assert_eq!(parse_response("OK"), Response::Ok);
        assert_eq!(parse_response("ok\r"), Response::Ok);
        assert_eq!(
            parse_response("OK state=busy color=255,0,0 effect=solid"),
            Response::Ok
        );
        assert_eq!(
            parse_response("ERR unknown_command"),
            Response::Err("unknown_command".into())
        );
        assert_eq!(
            parse_response("PONG busylight 1.0.0\r\n"),
            Response::Pong {
                version: "1.0.0".into()
            }
        );
        assert_eq!(
            parse_response("pong BusyLight"),
            Response::Pong {
                version: String::new()
            }
        );
        assert_eq!(
            parse_response("PONG other 1"),
            Response::Other("PONG other 1".into())
        );
        assert_eq!(parse_response("garbage"), Response::Other("garbage".into()));
    }
}
