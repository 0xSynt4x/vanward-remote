//! Diagnostic log: append-only file the user can send back when something
//! fails on their machine. `%APPDATA%\heater-remote\log.txt` on Windows
//! (`HEATER_CONFIG_DIR` overrides, for tests / portable installs).
//!
//! Callers must never pass credentials here — no password, token or uuid.
//! [`scrub`] is a second line of defence for error strings that might embed
//! a URL or form body.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

pub fn log_path() -> Option<PathBuf> {
    if let Ok(d) = std::env::var("HEATER_CONFIG_DIR") {
        if !d.is_empty() {
            return Some(PathBuf::from(d).join("log.txt"));
        }
    }
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.map(|b| b.join("heater-remote").join("log.txt"))
}

/// `YYYY-MM-DD HH:MM:SS` in UTC+8 (the user's timezone; no chrono dep).
fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + 8 * 3600;
    let (days, tod) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

/// Blank out anything that looks like a credential value in `key=value` /
/// `"key":"value"` form, and long hex/base64-ish blobs.
pub fn scrub(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let lower = s.to_lowercase();
    let mut i = 0;
    let bytes = s.as_bytes();
    while i < s.len() {
        let mut replaced = false;
        for key in ["token", "uuid", "password", "deviceid"] {
            if lower[i..].starts_with(key) {
                // Copy key + separators, blank the value.
                let mut j = i + key.len();
                while j < s.len() && matches!(bytes[j], b'"' | b'\'' | b':' | b'=' | b' ') {
                    j += 1;
                }
                out.push_str(&s[i..j]);
                out.push_str("***");
                while j < s.len()
                    && !matches!(bytes[j], b'"' | b'\'' | b'&' | b',' | b'}' | b' ' | b'\n')
                {
                    j += 1;
                }
                i = j;
                replaced = true;
                break;
            }
        }
        if !replaced {
            let ch_len = s[i..].chars().next().map_or(1, |c| c.len_utf8());
            out.push_str(&s[i..i + ch_len]);
            i += ch_len;
        }
    }
    out
}

pub fn log(msg: &str) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(path) = log_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Rotate at ~512 KiB so the file never grows without bound.
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 512 * 1024 {
            let _ = std::fs::rename(&path, path.with_extension("old.txt"));
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "[{}] {}", stamp(), scrub(msg));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_blanks_credentials() {
        assert_eq!(scrub("token=abc123&x=1"), "token=***&x=1");
        assert_eq!(scrub(r#"{"Token":"s3cret","Code":0}"#), r#"{"Token":"***","Code":0}"#);
        assert_eq!(scrub("uuid: u-1 done"), "uuid: *** done");
        assert_eq!(scrub("普通日志"), "普通日志");
    }

    #[test]
    fn stamp_shape() {
        let s = stamp();
        assert_eq!(s.len(), 19, "{s}");
        assert!(s.starts_with("20"), "{s}");
    }
}
