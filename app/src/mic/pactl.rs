//! Parser für `LC_ALL=C pactl list source-outputs` und `pactl list short sources`.
//! Auf allen Plattformen kompiliert, damit die Tests überall laufen.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SourceOutput {
    pub index: u32,
    pub source: Option<u32>,
    pub corked: bool,
    pub props: HashMap<String, String>,
}

impl SourceOutput {
    fn prop(&self, key: &str) -> &str {
        self.props.get(key).map(String::as_str).unwrap_or("")
    }
}

pub fn parse_source_outputs(text: &str) -> Vec<SourceOutput> {
    let mut list = Vec::new();
    let mut current: Option<SourceOutput> = None;
    let mut in_props = false;

    for raw in text.lines() {
        let line = raw.trim();
        if let Some(idx) = line.strip_prefix("Source Output #") {
            list.extend(current.take());
            current = Some(SourceOutput {
                index: idx.trim().parse().unwrap_or(0),
                ..Default::default()
            });
            in_props = false;
            continue;
        }
        let Some(cur) = current.as_mut() else {
            continue;
        };
        if in_props {
            if let Some((k, v)) = line.split_once(" = ") {
                cur.props
                    .insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
            }
        } else if line == "Properties:" {
            in_props = true;
        } else if let Some(v) = line.strip_prefix("Source:") {
            cur.source = v.trim().parse().ok();
        } else if let Some(v) = line.strip_prefix("Corked:") {
            cur.corked = v.trim() == "yes";
        }
    }
    list.extend(current);
    list
}

/// Indizes aller Monitor-Quellen (Ausgänge, keine Mikrofone).
pub fn parse_monitor_sources(short: &str) -> HashSet<u32> {
    short
        .lines()
        .filter_map(|l| {
            let mut cols = l.split('\t');
            let index = cols.next()?.trim().parse().ok()?;
            let name = cols.next()?.trim();
            name.ends_with(".monitor").then_some(index)
        })
        .collect()
}

const IGNORED_APPS: &[&str] = &[
    "pavucontrol",
    "pulseaudio volume control",
    "pwvucontrol",
    "gnome-control-center",
    "org.gnome.settings",
    "plasma-pa",
];

/// Läuft der Stream und stammt er nicht von einem Pegel-Messer?
pub fn is_candidate(o: &SourceOutput) -> bool {
    if o.corked {
        return false;
    }
    if o.prop("media.name").eq_ignore_ascii_case("peak detect")
        || o.prop("stream.monitor") == "true"
    {
        return false;
    }
    let app = [
        o.prop("application.name"),
        o.prop("application.id"),
        o.prop("application.process.binary"),
    ]
    .join(" ")
    .to_lowercase();
    !IGNORED_APPS.iter().any(|a| app.contains(a))
}

/// App hinter einem Stream: Name für die Anzeige, Programm und App-ID zum Vergleichen.
pub fn user(o: &SourceOutput) -> super::MicUser {
    let binary = o.prop("application.process.binary");
    let name = match o.prop("application.name") {
        "" => binary,
        n => n,
    };
    super::MicUser {
        name: name.to_string(),
        id: [binary, o.prop("application.id")]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" "),
    }
}

pub fn is_capture(o: &SourceOutput, monitors: &HashSet<u32>) -> bool {
    is_candidate(o) && !o.source.is_some_and(|s| monitors.contains(&s))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUTS: &str = r#"Source Output #42
	Driver: PipeWire
	Owner Module: n/a
	Client: 41
	Source: 56
	Sample Specification: float32le 1ch 48000Hz
	Channel Map: mono
	Format: pcm, format.sample_format = "\"float32le\""  format.rate = "48000"
	Corked: no
	Mute: no
	Volume: mono: 65536 / 100% / 0.00 dB
	        balance 0.00
	Buffer Latency: 0 usec
	Source Latency: 0 usec
	Resample method: PipeWire
	Properties:
		media.name = "Peak detect"
		application.name = "PulseAudio Volume Control"
		application.id = "org.PulseAudio.pavucontrol"
		application.process.binary = "pavucontrol"

Source Output #77
	Driver: PipeWire
	Owner Module: n/a
	Client: 70
	Source: 60
	Sample Specification: s16le 1ch 48000Hz
	Corked: no
	Mute: no
	Properties:
		media.name = "RecordStream"
		application.name = "Firefox"
		application.process.binary = "firefox"

Source Output #78
	Driver: PipeWire
	Client: 71
	Source: 58
	Corked: no
	Properties:
		media.name = "record"
		application.name = "OBS"

Source Output #79
	Driver: PipeWire
	Client: 72
	Source: 60
	Corked: yes
	Properties:
		application.name = "Discord"
"#;

    const SOURCES: &str = "56\talsa_output.pci-0000_00_1f.3.analog-stereo.monitor\tPipeWire\ts32le 2ch 48000Hz\tSUSPENDED\n\
58\talsa_output.usb-headset.analog-stereo.monitor\tPipeWire\ts16le 2ch 48000Hz\tRUNNING\n\
60\talsa_input.usb-headset.mono-fallback\tPipeWire\ts16le 1ch 48000Hz\tRUNNING\n";

    #[test]
    fn user_from_stream() {
        let outs = parse_source_outputs(OUTPUTS);
        let ff = outs.iter().find(|o| o.index == 77).unwrap();
        let u = user(ff);
        assert_eq!(u.name, "Firefox");
        assert_eq!(u.id, "firefox");
        assert!(super::super::triggers(&u, true, &["firefox".into()]));
    }

    #[test]
    fn parses_source_outputs() {
        let outs = parse_source_outputs(OUTPUTS);
        assert_eq!(outs.len(), 4);
        assert_eq!(outs[0].index, 42);
        assert_eq!(outs[0].source, Some(56));
        assert!(!outs[0].corked);
        assert_eq!(outs[0].prop("media.name"), "Peak detect");
        assert_eq!(outs[1].prop("application.name"), "Firefox");
        assert!(outs[3].corked);
        // Format-Zeile vor "Properties:" darf nicht als Property gelten
        assert!(outs[0].props.keys().all(|k| !k.starts_with("Format")));
    }

    #[test]
    fn parses_monitors() {
        let m = parse_monitor_sources(SOURCES);
        assert_eq!(m, HashSet::from([56, 58]));
    }

    #[test]
    fn filters_streams() {
        let outs = parse_source_outputs(OUTPUTS);
        let m = parse_monitor_sources(SOURCES);
        let active: Vec<u32> = outs
            .iter()
            .filter(|o| is_capture(o, &m))
            .map(|o| o.index)
            .collect();
        // 42 = pavucontrol, 78 = nimmt Monitor auf, 79 = pausiert
        assert_eq!(active, vec![77]);
    }

    #[test]
    fn empty_output_means_idle() {
        assert!(parse_source_outputs("").is_empty());
        assert!(parse_monitor_sources("").is_empty());
    }
}
