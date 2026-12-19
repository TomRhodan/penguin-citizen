//! Writes the telemetry cvars into every channel's `USER.cfg`.

use std::fs;

use crate::sc_config::{sc_base_dir, validate_version};

const KEY_ENABLED: &str = "server.game.telemetry.enabled";
const KEY_PASSPHRASE: &str = "server.game.telemetry.passphrase";

/// Upserts `server.game.telemetry.enabled = 1` and `.passphrase = <p>`.
///
/// Keys are matched case-insensitively and whitespace-tolerant; matching lines
/// are replaced in place (duplicates dropped), all other lines are kept as-is.
/// The file's line ending (CRLF if any `\r\n` is present) is preserved.
pub fn upsert_telemetry_lines(content: &str, passphrase: &str) -> String {
    let eol = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let new_enabled = format!("{KEY_ENABLED} = 1");
    let new_pass = format!("{KEY_PASSPHRASE} = {passphrase}");

    let mut out: Vec<String> = Vec::new();
    let (mut seen_enabled, mut seen_pass) = (false, false);
    for raw in content.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let key = line.split('=').next().unwrap_or("").trim().to_ascii_lowercase();
        let has_eq = line.contains('=');
        if has_eq && key == KEY_ENABLED {
            if !seen_enabled {
                out.push(new_enabled.clone());
                seen_enabled = true;
            }
        } else if has_eq && key == KEY_PASSPHRASE {
            if !seen_pass {
                out.push(new_pass.clone());
                seen_pass = true;
            }
        } else {
            out.push(line.to_string());
        }
    }
    // `split` yields a trailing empty element when the content ends with a newline
    // (or is empty); drop it so we can re-add exactly one terminator below.
    if out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    if !seen_enabled {
        out.push(new_enabled);
    }
    if !seen_pass {
        out.push(new_pass);
    }
    let mut result = out.join(eol);
    result.push_str(eol);
    result
}

/// Lists channel folder names (subfolders of `StarCitizen/` containing
/// `Bin64` or `Data.p4k`). Missing directories yield an empty list.
fn list_channels(install_path: &str) -> Vec<String> {
    // Reuse sc_base_dir for the path layout: its parent is the StarCitizen dir.
    let Ok(probe) = sc_base_dir(install_path, "LIVE") else {
        return Vec::new();
    };
    let Some(sc_dir) = probe.parent() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(sc_dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| {
            let p = e.path();
            p.is_dir() && (p.join("Bin64").exists() || p.join("Data.p4k").exists())
        })
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| validate_version(n).is_ok())
        .collect();
    names.sort();
    names
}

fn write_channel(install_path: &str, channel: &str, passphrase: &str) -> Result<(), String> {
    let cfg_path = sc_base_dir(install_path, channel)?.join("USER.cfg");
    let existing = match fs::read_to_string(&cfg_path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("read {}: {e}", cfg_path.display())),
    };
    let updated = upsert_telemetry_lines(&existing, passphrase);
    if updated != existing {
        fs::write(&cfg_path, updated).map_err(|e| format!("write {}: {e}", cfg_path.display()))?;
    }
    Ok(())
}

/// Writes the telemetry lines into the `USER.cfg` of every channel.
///
/// Returns the channel names written. Errors are logged, never returned, so a
/// failure here can never block a game launch.
pub fn apply_to_all_channels(install_path: &str, passphrase: &str) -> Vec<String> {
    let mut done = Vec::new();
    for channel in list_channels(install_path) {
        match write_channel(install_path, &channel, passphrase) {
            Ok(()) => done.push(channel),
            Err(e) => log::warn!("telemetry: USER.cfg for {channel} not updated: {e}"),
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn adds_lines_to_empty() {
        let out = upsert_telemetry_lines("", "abc");
        assert!(out.contains("server.game.telemetry.enabled = 1"));
        assert!(out.contains("server.game.telemetry.passphrase = abc"));
    }

    #[test]
    fn replaces_existing_without_duplicates() {
        let inp = "r.graphicsRenderer = 1\r\nserver.game.telemetry.enabled=0\r\nSERVER.GAME.TELEMETRY.PASSPHRASE = old\r\n";
        let out = upsert_telemetry_lines(inp, "new");
        assert_eq!(out.matches("telemetry.enabled").count(), 1);
        assert_eq!(out.to_lowercase().matches("telemetry.passphrase").count(), 1);
        assert!(out.contains("server.game.telemetry.enabled = 1"));
        assert!(out.contains("server.game.telemetry.passphrase = new"));
        assert!(out.contains("r.graphicsRenderer = 1\r\n"));
        assert!(!out.replace("\r\n", "").contains('\n'), "CRLF must be kept");
    }

    #[test]
    fn idempotent() {
        let once = upsert_telemetry_lines("a = 1\n", "p");
        assert_eq!(upsert_telemetry_lines(&once, "p"), once);
    }

    #[test]
    fn appends_after_file_without_trailing_newline() {
        let out = upsert_telemetry_lines("a = 1", "p");
        assert!(out.starts_with("a = 1\n"));
    }

    #[test]
    fn does_not_touch_similar_keys() {
        let out = upsert_telemetry_lines("server.game.telemetry.trigger.actions.enabled = 0\n", "p");
        assert!(out.contains("server.game.telemetry.trigger.actions.enabled = 0\n"));
    }

    #[test]
    fn apply_skips_missing_sc_dir() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(apply_to_all_channels(tmp.path().to_str().unwrap(), "p").is_empty());
    }

    #[test]
    fn apply_writes_every_channel() {
        let tmp = tempfile::tempdir().unwrap();
        let sc = tmp.path().join("drive_c/Program Files/Roberts Space Industries/StarCitizen");
        fs::create_dir_all(sc.join("LIVE/Bin64")).unwrap();
        fs::create_dir_all(sc.join("PTU")).unwrap();
        fs::write(sc.join("PTU/Data.p4k"), b"").unwrap();
        fs::create_dir_all(sc.join("not-a-channel")).unwrap();
        let mut got = apply_to_all_channels(tmp.path().to_str().unwrap(), "pw1");
        got.sort();
        assert_eq!(got, vec!["LIVE".to_string(), "PTU".to_string()]);
        for ch in ["LIVE", "PTU"] {
            let c = fs::read_to_string(sc.join(ch).join("USER.cfg")).unwrap();
            assert!(c.contains("server.game.telemetry.passphrase = pw1"));
        }
        assert!(!sc.join("not-a-channel/USER.cfg").exists());
    }
}
