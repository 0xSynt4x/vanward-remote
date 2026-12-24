//! Local persistence for the reservation setup.
//!
//! The firmware reuses the appointment registers as a clock while another
//! mode is active, so the times read back from the device outside
//! appointment mode are garbage — that is exactly the vendor app's bug
//! (set a reservation, switch mode, switch back, times are scrambled).
//! The setup therefore lives here, on this machine: the sheet always
//! shows the local copy, and confirming re-sends the whole setup.
//!
//! The device has a single temperature register for appointment mode,
//! so the setup is three slot times/switches plus one unified
//! temperature. The old per-slot-temperature file format is migrated on
//! load (first enabled slot's temperature wins, else the first slot's).

use crate::app::{ReserveSetup, Slot};
use heater_remote::core::TimeOfDay;
use std::path::PathBuf;

pub fn default_setup() -> ReserveSetup {
    ReserveSetup {
        slots: [
            Slot { time: TimeOfDay { hour: 7, minute: 0 }, on: true },
            Slot { time: TimeOfDay { hour: 19, minute: 30 }, on: false },
            Slot { time: TimeOfDay { hour: 22, minute: 0 }, on: false },
        ],
        temp: 45,
    }
}

fn config_path() -> Option<PathBuf> {
    // HEATER_CONFIG_DIR overrides (tests / portable installs).
    if let Ok(d) = std::env::var("HEATER_CONFIG_DIR") {
        if !d.is_empty() {
            return Some(PathBuf::from(d).join("slots.txt"));
        }
    }
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("heater-remote").join("slots.txt"))
}

/// New format:
/// ```text
/// temp 65
/// 08:00 1
/// 14:00 1
/// 19:59 0
/// ```
pub fn format_setup(setup: &ReserveSetup) -> String {
    let mut out = format!("temp {}\n", setup.temp.clamp(35, 75));
    for s in &setup.slots {
        out.push_str(&format!(
            "{:02}:{:02} {}\n",
            s.time.hour, s.time.minute, s.on as u8
        ));
    }
    out
}

/// Parse new format, or migrate the old per-slot format
/// (`HH:MM temp on` per line): unified temperature is the first enabled
/// slot's, else the first slot's. Slot times/switches are preserved.
pub fn parse_setup(text: &str) -> Option<ReserveSetup> {
    let mut setup = default_setup();
    let mut n = 0usize;
    let mut legacy_temps: Vec<(u32, bool)> = Vec::new();
    let mut saw_temp_line = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split_whitespace();
        let first = it.next()?;
        if first == "temp" {
            setup.temp = it.next()?.parse::<u32>().ok()?.clamp(35, 75);
            saw_temp_line = true;
            continue;
        }
        if n >= 3 {
            break;
        }
        let (h, m) = first.split_once(':')?;
        let time = TimeOfDay::new(h.parse().ok()?, m.parse().ok()?)?;
        let rest: Vec<&str> = it.collect();
        let on = match rest.len() {
            // New: `HH:MM on`
            1 => matches!(rest[0], "1" | "true" | "on"),
            // Legacy: `HH:MM temp on`
            2 => {
                let temp: u32 = rest[0].parse().ok()?;
                let on = matches!(rest[1], "1" | "true" | "on");
                legacy_temps.push((temp.clamp(35, 75), on));
                on
            }
            _ => return None,
        };
        setup.slots[n] = Slot { time, on };
        n += 1;
    }
    if n != 3 {
        return None;
    }
    if !saw_temp_line && !legacy_temps.is_empty() {
        setup.temp = legacy_temps
            .iter()
            .find(|(_, on)| *on)
            .or_else(|| legacy_temps.first())
            .map(|(t, _)| *t)
            .unwrap_or(45);
    }
    Some(setup)
}

pub fn load_setup() -> ReserveSetup {
    config_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| parse_setup(&t))
        .unwrap_or_else(default_setup)
}

pub fn save_setup(setup: &ReserveSetup) {
    let Some(path) = config_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Write-then-rename so a crash mid-write cannot corrupt the setup.
    let tmp = path.with_extension("txt.tmp");
    if std::fs::write(&tmp, format_setup(setup)).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_roundtrip() {
        let s = ReserveSetup {
            slots: [
                Slot { time: TimeOfDay { hour: 6, minute: 45 }, on: true },
                Slot { time: TimeOfDay { hour: 18, minute: 5 }, on: false },
                Slot { time: TimeOfDay { hour: 23, minute: 59 }, on: true },
            ],
            temp: 65,
        };
        assert_eq!(parse_setup(&format_setup(&s)), Some(s));
    }

    #[test]
    fn legacy_per_slot_temps_migrate_to_unified() {
        // User's existing file shape: times must survive, unified temp is
        // the first enabled slot's (65), not a later slot's.
        let old = "08:00 65 1\n14:00 55 1\n19:59 50 0\n";
        let s = parse_setup(old).unwrap();
        assert_eq!(s.temp, 65);
        assert_eq!(s.slots[0].time.to_string(), "08:00");
        assert_eq!(s.slots[1].time.to_string(), "14:00");
        assert_eq!(s.slots[2].time.to_string(), "19:59");
        assert!(s.slots[0].on && s.slots[1].on && !s.slots[2].on);
    }

    #[test]
    fn legacy_all_off_uses_first_temp() {
        let s = parse_setup("08:00 60 0\n14:00 55 0\n19:59 50 0\n").unwrap();
        assert_eq!(s.temp, 60);
    }

    #[test]
    fn garbage_is_rejected() {
        assert_eq!(parse_setup("hello\n"), None);
        assert_eq!(parse_setup("25:00 1\n07:00 1\n07:00 1\n"), None);
        assert_eq!(parse_setup("07:00 1\n"), None);
    }
}
