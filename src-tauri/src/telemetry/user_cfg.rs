//! Writes the telemetry cvars into every channel's `USER.cfg`.

use std::fs;

use crate::sc_config::{sc_base_dir, user_cfg_path, validate_version};

const KEY_ENABLED: &str = "server.game.telemetry.enabled";
const KEY_PASSPHRASE: &str = "server.game.telemetry.passphrase";
const KEY_ACTIONS: &str = "server.game.telemetry.trigger.actions.enabled";

/// Upserts `server.game.telemetry.enabled = 1` and `.passphrase = <p>`, plus the
/// actions cvar: `trigger.actions.enabled = 1` when `actions` is set; when not,
/// an existing actions line is set to `0` and none is added.
///
/// Keys are matched case-insensitively and whitespace-tolerant; matching lines
/// are replaced in place (duplicates dropped), all other lines are kept as-is.
/// The file's line ending (CRLF if any `\r\n` is present) is preserved.
pub fn upsert_telemetry_lines(content: &str, passphrase: &str, actions: bool) -> String {
    let eol = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let new_enabled = format!("{KEY_ENABLED} = 1");
    let new_pass = format!("{KEY_PASSPHRASE} = {passphrase}");
    let new_actions = format!("{KEY_ACTIONS} = {}", u8::from(actions));

    let mut out: Vec<String> = Vec::new();
    let (mut seen_enabled, mut seen_pass, mut seen_actions) = (false, false, false);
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
        } else if has_eq && key == KEY_ACTIONS {
            if !seen_actions {
                out.push(new_actions.clone());
                seen_actions = true;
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
    if !seen_actions && actions {
        out.push(new_actions);
    }
    let mut result = out.join(eol);
    result.push_str(eol);
    result
}

/// Lists channel folder names (subfolders of `StarCitizen/` containing
/// `Bin64` or `Data.p4k`). Missing directories yield an empty list.
pub(crate) fn list_channels(install_path: &str) -> Vec<String> {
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

/// Every folder in `StarCitizen/`, with or without a game: any of them may still
/// hold settings. An error when the game folder or a channel is there but cannot
/// be read, e.g. a link to a drive that is not mounted.
pub(crate) fn list_channel_folders(install_path: &str) -> Result<Vec<String>, String> {
    let live = sc_base_dir(install_path, "LIVE")?;
    let sc_dir = live.parent().ok_or("no game folder")?;
    let unreachable = |p: &std::path::Path| fs::symlink_metadata(p).is_ok() && fs::metadata(p).is_err();
    if let Some(p) = sc_dir.ancestors().find(|p| unreachable(p)) {
        return Err(format!("{} cannot be reached", p.display()));
    }
    let entries = match fs::read_dir(sc_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("read {}: {e}", sc_dir.display())),
    };
    let mut names = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        if unreachable(&path) {
            return Err(format!("{} cannot be reached", path.display()));
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if path.is_dir() && validate_version(&name).is_ok() {
            names.push(name);
        }
    }
    Ok(names)
}

/// Reads `USER.cfg` of a channel, applies `transform` and writes it back only
/// when the content changed. A missing file counts as empty when `create` is
/// set; otherwise it is left missing (nothing written, `Ok`).
pub(crate) fn write_user_cfg(
    install_path: &str,
    channel: &str,
    create: bool,
    transform: impl Fn(&str) -> String,
) -> Result<(), String> {
    let cfg_path = user_cfg_path(&sc_base_dir(install_path, channel)?);
    let existing = match fs::read_to_string(&cfg_path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !create => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("read {}: {e}", cfg_path.display())),
    };
    let updated = transform(&existing);
    if updated != existing {
        fs::write(&cfg_path, updated).map_err(|e| format!("write {}: {e}", cfg_path.display()))?;
    }
    Ok(())
}

/// Sets (or adds) `server.game.telemetry.enabled = 0`; passphrase and actions
/// lines stay untouched. Same matching and line-ending rules as
/// [`upsert_telemetry_lines`].
pub fn disable_telemetry_line(content: &str) -> String {
    let eol = if content.contains("\r\n") { "\r\n" } else { "\n" };
    let new_enabled = format!("{KEY_ENABLED} = 0");
    let mut out: Vec<String> = Vec::new();
    let mut seen = false;
    for raw in content.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let key = line.split('=').next().unwrap_or("").trim().to_ascii_lowercase();
        if line.contains('=') && key == KEY_ENABLED {
            if !seen {
                out.push(new_enabled.clone());
                seen = true;
            }
        } else {
            out.push(line.to_string());
        }
    }
    if out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    if !seen {
        out.push(new_enabled);
    }
    let mut result = out.join(eol);
    result.push_str(eol);
    result
}

/// Like [`disable_telemetry_line`], and also removes the passphrase and actions lines.
pub fn clear_telemetry_lines(content: &str) -> String {
    let kept: String = content
        .split_inclusive('\n')
        .filter(|line| {
            let key = line.split('=').next().unwrap_or("").trim().to_ascii_lowercase();
            !(line.contains('=') && (key == KEY_PASSPHRASE || key == KEY_ACTIONS))
        })
        .collect();
    disable_telemetry_line(&kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_lines_to_empty() {
        let out = upsert_telemetry_lines("", "abc", false);
        assert!(out.contains("server.game.telemetry.enabled = 1"));
        assert!(out.contains("server.game.telemetry.passphrase = abc"));
    }

    #[test]
    fn replaces_existing_without_duplicates() {
        let inp = "r.graphicsRenderer = 1\r\nserver.game.telemetry.enabled=0\r\nSERVER.GAME.TELEMETRY.PASSPHRASE = old\r\n";
        let out = upsert_telemetry_lines(inp, "new", false);
        assert_eq!(out.matches("telemetry.enabled").count(), 1);
        assert_eq!(out.to_lowercase().matches("telemetry.passphrase").count(), 1);
        assert!(out.contains("server.game.telemetry.enabled = 1"));
        assert!(out.contains("server.game.telemetry.passphrase = new"));
        assert!(out.contains("r.graphicsRenderer = 1\r\n"));
        assert!(!out.replace("\r\n", "").contains('\n'), "CRLF must be kept");
    }

    #[test]
    fn a_lowercase_user_cfg_is_used_instead_of_a_second_file() {
        let tmp = tempfile::tempdir().unwrap();
        let install = tmp.path().to_str().unwrap();
        let live = sc_base_dir(install, "LIVE").unwrap();
        fs::create_dir_all(&live).unwrap();
        fs::write(live.join("user.cfg"), "r_vsync = 0\n").unwrap();

        write_user_cfg(install, "LIVE", true, |c| format!("{c}new = 1\n")).unwrap();
        assert_eq!(fs::read_to_string(live.join("user.cfg")).unwrap(), "r_vsync = 0\nnew = 1\n");
        assert_eq!(fs::read_dir(&live).unwrap().count(), 1);

        // With both files, USER.cfg stays the one that is used
        fs::write(live.join("USER.cfg"), "").unwrap();
        assert_eq!(user_cfg_path(&live), live.join("USER.cfg"));
    }

    #[test]
    fn idempotent() {
        let once = upsert_telemetry_lines("a = 1\n", "p", true);
        assert_eq!(upsert_telemetry_lines(&once, "p", true), once);
    }

    #[test]
    fn appends_after_file_without_trailing_newline() {
        let out = upsert_telemetry_lines("a = 1", "p", false);
        assert!(out.starts_with("a = 1\n"));
    }

    #[test]
    fn does_not_touch_similar_keys() {
        let out = upsert_telemetry_lines("server.game.telemetry.trigger.actions.enabled = 0\n", "p", false);
        assert!(out.contains("server.game.telemetry.trigger.actions.enabled = 0\n"));
    }

    #[test]
    fn disable_line_sets_zero_and_keeps_passphrase() {
        let inp = "a = 1\r\nserver.game.telemetry.enabled = 1\r\nserver.game.telemetry.passphrase = secret\r\n";
        let out = disable_telemetry_line(inp);
        assert!(out.contains("server.game.telemetry.enabled = 0\r\n"));
        assert!(out.contains("server.game.telemetry.passphrase = secret\r\n"));
        assert!(out.contains("a = 1\r\n"));
        assert_eq!(disable_telemetry_line(&out), out);
        assert_eq!(disable_telemetry_line("").trim(), "server.game.telemetry.enabled = 0");
    }

    #[test]
    fn clear_removes_passphrase_and_actions_only() {
        let inp = "a = 1\r\nSERVER.GAME.TELEMETRY.PASSPHRASE=secret\r\nserver.game.telemetry.enabled = 1\r\nserver.game.telemetry.trigger.actions.enabled = 1\r\nb = 2\r\n";
        let out = clear_telemetry_lines(inp);
        assert_eq!(out, "a = 1\r\nserver.game.telemetry.enabled = 0\r\nb = 2\r\n");
        assert_eq!(clear_telemetry_lines(&out), out);
    }

    const ACTIONS_ON: &str = "server.game.telemetry.trigger.actions.enabled = 1";

    #[test]
    fn actions_line_added_when_enabled() {
        let out = upsert_telemetry_lines("a = 1\n", "p", true);
        assert!(out.contains(ACTIONS_ON));
    }

    #[test]
    fn actions_line_zeroed_when_disabled_and_present() {
        let inp = "Server.Game.Telemetry.Trigger.Actions.Enabled=1\nserver.game.telemetry.trigger.actions.enabled = 1\n";
        let out = upsert_telemetry_lines(inp, "p", false);
        assert_eq!(out.to_lowercase().matches("trigger.actions.enabled").count(), 1);
        assert!(out.contains("server.game.telemetry.trigger.actions.enabled = 0"));
        assert!(!out.contains(ACTIONS_ON));
    }

    #[test]
    fn actions_line_not_added_when_disabled_and_absent() {
        let out = upsert_telemetry_lines("a = 1\n", "p", false);
        assert!(!out.contains("trigger.actions.enabled"));
    }

    #[test]
    fn actions_line_keeps_crlf_and_is_idempotent() {
        let once = upsert_telemetry_lines("a = 1\r\n", "p", true);
        assert!(once.contains(&format!("{ACTIONS_ON}\r\n")));
        assert!(!once.replace("\r\n", "").contains('\n'), "CRLF must be kept");
        assert_eq!(upsert_telemetry_lines(&once, "p", true), once);
    }
}
