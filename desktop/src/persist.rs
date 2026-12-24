//! Local persistence for the reservation slots.
//!
//! The firmware reuses the appointment registers as a clock while another
//! mode is active, so the times read back from the device outside
//! appointment mode are garbage — that is exactly the vendor app's bug
//! (set a reservation, switch mode, switch back, times are scrambled).
//! The slots therefore live here, on this machine: the sheet always shows
//! the local copy, and confirming re-sends the whole setup to the device.

use crate::app::Slot;
use heater_core::TimeOfDay;
use std::path::PathBuf;

pub fn default_slots() -> [Slot; 3] {
    [
        Slot {
            time: TimeOfDay { hour: 7, minute: 0 },
            temp: 45,
            on: true,
        },
        Slot {
            time: TimeOfDay {
                hour: 19,
                minute: 30,
            },
            temp: 42,
            on: false,
        },
        Slot {
            time: TimeOfDay {
                hour: 22,
                minute: 0,
            },
            temp: 40,
            on: false,
        },
    ]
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

/// `HH:MM temp on` per line, e.g. `07:00 45 1`.
pub fn format_slots(slots: &[Slot; 3]) -> String {
    slots
        .iter()
        .map(|s| {
            format!(
                "{:02}:{:02} {} {}\n",
                s.time.hour, s.time.minute, s.temp, s.on as u8
            )
        })
        .collect()
}

pub fn parse_slots(text: &str) -> Option<[Slot; 3]> {
    let mut out = default_slots();
    let mut n = 0;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if n >= 3 {
            break;
        }
        let mut it = line.split_whitespace();
        let (h, m) = it.next()?.split_once(':')?;
        let time = TimeOfDay::new(h.parse().ok()?, m.parse().ok()?)?;
        let temp: u32 = it.next()?.parse().ok()?;
        let on = matches!(it.next()?, "1" | "true" | "on");
        out[n] = Slot {
            time,
            temp: temp.clamp(35, 75),
            on,
        };
        n += 1;
    }
    (n == 3).then_some(out)
}

pub fn load_slots() -> [Slot; 3] {
    config_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| parse_slots(&t))
        .unwrap_or_else(default_slots)
}

pub fn save_slots(slots: &[Slot; 3]) {
    let Some(path) = config_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Write-then-rename so a crash mid-write cannot corrupt the slots.
    let tmp = path.with_extension("txt.tmp");
    if std::fs::write(&tmp, format_slots(slots)).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_roundtrip() {
        let s = [
            Slot {
                time: TimeOfDay {
                    hour: 6,
                    minute: 45,
                },
                temp: 50,
                on: true,
            },
            Slot {
                time: TimeOfDay {
                    hour: 18,
                    minute: 5,
                },
                temp: 35,
                on: false,
            },
            Slot {
                time: TimeOfDay {
                    hour: 23,
                    minute: 59,
                },
                temp: 75,
                on: true,
            },
        ];
        assert_eq!(parse_slots(&format_slots(&s)), Some(s));
    }

    #[test]
    fn garbage_is_rejected() {
        assert_eq!(parse_slots("hello\n"), None);
        assert_eq!(parse_slots("25:00 45 1\n07:00 45 1\n07:00 45 1\n"), None);
        assert_eq!(parse_slots("07:00 45 1\n"), None);
    }
}
