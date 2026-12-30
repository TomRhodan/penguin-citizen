//! Writes the game's telemetry settings per channel: three attributes in
//! `attributes.xml` and the matching cvars in `USER.cfg`.
//!
//! Only `GameTelemetryEnabled`, `GameTelemetryPassphrase` and
//! `GameTelemetryTriggerActions` are ever touched in `attributes.xml`; a missing
//! file is never created. Callers must make sure the game is not running.

use std::path::{Path, PathBuf};

use super::user_cfg::{clear_telemetry_lines, disable_telemetry_line, list_channels, upsert_telemetry_lines, write_user_cfg};
use crate::sc_config::versions::{merge_attributes_file, merge_attributes_str, write_attributes_atomic, MergeOutcome};
use crate::sc_config::{parse_attributes_str, sc_base_dir};

const ATTR_ENABLED: &str = "GameTelemetryEnabled";
const ATTR_PASSPHRASE: &str = "GameTelemetryPassphrase";
const ATTR_ACTIONS: &str = "GameTelemetryTriggerActions";

/// Desired telemetry state for the game. Deliberately no `Debug`: the
/// passphrase must not leak into logs.
pub enum GameTelemetry<'a> {
    On { passphrase: &'a str, actions: bool },
    /// Off, but the passphrase and actions values stay in the files.
    Off,
    /// Off, with the passphrase and actions values removed.
    Cleared,
}

/// Result of writing one channel. Not `Debug` for the same reason.
pub struct ChannelWrite {
    pub channel: String,
    pub user_cfg: Result<(), String>,
    pub attributes: Result<MergeOutcome, String>,
}

/// `<install>/…/StarCitizen/<channel>/user/client/0/Profiles/default/attributes.xml`
pub fn attributes_path(install_path: &str, channel: &str) -> Result<PathBuf, String> {
    Ok(sc_base_dir(install_path, channel)?.join("user/client/0/Profiles/default/attributes.xml"))
}

pub fn apply_to_channel(install_path: &str, channel: &str, t: &GameTelemetry) -> ChannelWrite {
    let (user_cfg, attributes) = match t {
        GameTelemetry::On { passphrase, actions } => (
            write_user_cfg(install_path, channel, true, |c| upsert_telemetry_lines(c, passphrase, *actions)),
            attributes_path(install_path, channel).and_then(|p| {
                merge_attributes_file(
                    &p,
                    &[
                        (ATTR_ENABLED, "1"),
                        (ATTR_PASSPHRASE, passphrase),
                        (ATTR_ACTIONS, if *actions { "1" } else { "0" }),
                    ],
                )
            }),
        ),
        // Off never creates a USER.cfg: no file means telemetry is not switched on there.
        GameTelemetry::Off => (
            write_user_cfg(install_path, channel, false, disable_telemetry_line),
            attributes_path(install_path, channel).and_then(|p| merge_attributes_file(&p, &[(ATTR_ENABLED, "0")])),
        ),
        // An empty passphrase counts as none (see `channel_passphrases`).
        GameTelemetry::Cleared => (
            write_user_cfg(install_path, channel, false, clear_telemetry_lines),
            attributes_path(install_path, channel).and_then(|p| {
                merge_attributes_file(&p, &CLEARED)
            }),
        ),
    };
    ChannelWrite { channel: channel.to_string(), user_cfg, attributes }
}

/// Applies `t` to every channel folder. Errors are reported per channel, never
/// returned as a whole, so a failure can never block a game launch.
pub fn apply_to_all_channels(install_path: &str, t: &GameTelemetry) -> Vec<ChannelWrite> {
    list_channels(install_path)
        .iter()
        .map(|ch| apply_to_channel(install_path, ch, t))
        .collect()
}

/// Reads `GameTelemetryPassphrase` of every channel; LIVE first, then
/// alphabetical. Empty or unreadable values are `None`.
pub fn channel_passphrases(install_path: &str) -> Vec<(String, Option<String>)> {
    let mut channels = list_channels(install_path);
    channels.sort_by(|a, b| (a != "LIVE", a).cmp(&(b != "LIVE", b)));
    channels
        .into_iter()
        .map(|ch| {
            let pass = attributes_path(install_path, &ch)
                .ok()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|c| {
                    parse_attributes_str(&c)
                        .attrs
                        .into_iter()
                        .find(|a| a.name == ATTR_PASSPHRASE)
                        .map(|a| a.value)
                })
                .filter(|v| !v.is_empty());
            (ch, pass)
        })
        .collect()
}

/// The first channel (in list order) that has a passphrase: `(channel, passphrase)`.
pub fn adopt_passphrase(found: &[(String, Option<String>)]) -> Option<(String, String)> {
    found
        .iter()
        .find_map(|(ch, p)| p.as_ref().map(|p| (ch.clone(), p.clone())))
}

/// Channels that have a passphrase different from `chosen`.
pub fn disagreeing_channels(found: &[(String, Option<String>)], chosen: &str) -> Vec<String> {
    found
        .iter()
        .filter(|(_, p)| p.as_deref().is_some_and(|p| p != chosen))
        .map(|(ch, _)| ch.clone())
        .collect()
}

/// The telemetry attributes with their "off" values (see [`GameTelemetry::Cleared`]).
const CLEARED: [(&str, &str); 3] = [(ATTR_ENABLED, "0"), (ATTR_PASSPHRASE, ""), (ATTR_ACTIONS, "0")];

/// Copies a saved `attributes.xml` over the live one, but keeps the live
/// telemetry values: an old backup must not turn telemetry back on or bring
/// back a passphrase the user removed. A value only the backup has becomes "off".
pub(crate) fn restore_attributes(saved: &Path, live: &Path) -> Result<(), String> {
    let content = std::fs::read_to_string(saved).map_err(|e| format!("read {}: {e}", saved.display()))?;
    let current = std::fs::read_to_string(live).map(|c| parse_attributes_str(&c).attrs).unwrap_or_default();
    let in_backup = parse_attributes_str(&content).attrs;
    let changes: Vec<(&str, &str)> = CLEARED
        .into_iter()
        .filter_map(|(name, off)| {
            let live_value = current.iter().find(|a| a.name == name).map(|a| a.value.as_str());
            live_value
                .or_else(|| in_backup.iter().any(|a| a.name == name).then_some(off))
                .map(|value| (name, value))
        })
        .collect();
    write_attributes_atomic(live, &merge_attributes_str(&content, &changes)?)
}

/// Whether two `attributes.xml` files differ in telemetry values at most.
pub(crate) fn equal_except_telemetry(a: &Path, b: &Path) -> bool {
    let read = |p: &Path| {
        let mut parsed = parse_attributes_str(&std::fs::read_to_string(p).ok()?);
        parsed.canonicalize();
        parsed.attrs.retain(|x| CLEARED.iter().all(|(name, _)| x.name != *name));
        Some(parsed.attrs.into_iter().map(|x| (x.name, x.value)).collect::<Vec<_>>())
    };
    matches!((read(a), read(b)), (Some(a), Some(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ATTRS: &str = "<Attributes Version=\"35\">\n <Attr name=\"A\" value=\"1\"/>\n <Attr name=\"GameTelemetryDebugInfo\" value=\"1\"/>\n <Attr name=\"GameTelemetryEnabled\" value=\"0\"/>\n</Attributes>\n";

    /// Install layout with LIVE and PTU; returns (tempdir, StarCitizen dir).
    fn install() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let sc = tmp.path().join("drive_c/Program Files/Roberts Space Industries/StarCitizen");
        for ch in ["LIVE", "PTU"] {
            fs::create_dir_all(sc.join(ch).join("Bin64")).unwrap();
        }
        (tmp, sc)
    }

    fn put_attrs(sc: &std::path::Path, ch: &str, content: &str) -> PathBuf {
        let p = sc.join(ch).join("user/client/0/Profiles/default/attributes.xml");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, content).unwrap();
        p
    }

    fn attr(p: &std::path::Path, name: &str) -> Option<String> {
        parse_attributes_str(&fs::read_to_string(p).unwrap())
            .attrs
            .into_iter()
            .find(|a| a.name == name)
            .map(|a| a.value)
    }

    #[test]
    fn on_writes_all_channels_same_passphrase() {
        let (tmp, sc) = install();
        let live = put_attrs(&sc, "LIVE", ATTRS);
        let ptu = put_attrs(&sc, "PTU", ATTRS);
        let ip = tmp.path().to_str().unwrap();
        let r = apply_to_all_channels(ip, &GameTelemetry::On { passphrase: "pw1", actions: true });
        assert_eq!(r.len(), 2);
        for w in &r {
            assert!(w.user_cfg.is_ok());
            assert_eq!(w.attributes.as_ref().unwrap(), &MergeOutcome::Written);
        }
        for (ch, p) in [("LIVE", &live), ("PTU", &ptu)] {
            assert_eq!(attr(p, "GameTelemetryEnabled").as_deref(), Some("1"));
            assert_eq!(attr(p, "GameTelemetryPassphrase").as_deref(), Some("pw1"));
            assert_eq!(attr(p, "GameTelemetryTriggerActions").as_deref(), Some("1"));
            assert_eq!(attr(p, "GameTelemetryDebugInfo").as_deref(), Some("1"));
            let c = fs::read_to_string(sc.join(ch).join("USER.cfg")).unwrap();
            assert!(c.contains("server.game.telemetry.passphrase = pw1"));
        }
    }

    #[test]
    fn off_writes_enabled_zero_only() {
        let (tmp, sc) = install();
        let live = put_attrs(&sc, "LIVE", ATTRS);
        fs::write(
            sc.join("LIVE/USER.cfg"),
            "server.game.telemetry.enabled = 1\nserver.game.telemetry.passphrase = keep\n",
        )
        .unwrap();
        let ip = tmp.path().to_str().unwrap();
        apply_to_all_channels(ip, &GameTelemetry::On { passphrase: "keep", actions: false });
        let w = apply_to_channel(ip, "LIVE", &GameTelemetry::Off);
        assert!(w.user_cfg.is_ok());
        assert_eq!(w.attributes.unwrap(), MergeOutcome::Written);
        assert_eq!(attr(&live, "GameTelemetryEnabled").as_deref(), Some("0"));
        assert_eq!(attr(&live, "GameTelemetryPassphrase").as_deref(), Some("keep"));
        assert_eq!(attr(&live, "GameTelemetryTriggerActions").as_deref(), Some("0"));
        let c = fs::read_to_string(sc.join("LIVE/USER.cfg")).unwrap();
        assert!(c.contains("server.game.telemetry.enabled = 0"));
        assert!(c.contains("server.game.telemetry.passphrase = keep"));
    }

    #[test]
    fn cleared_removes_passphrase_and_actions_everywhere() {
        let (tmp, sc) = install();
        let live = put_attrs(&sc, "LIVE", ATTRS);
        fs::write(sc.join("LIVE/USER.cfg"), "r_VSync = 0\n").unwrap();
        let ip = tmp.path().to_str().unwrap();
        apply_to_all_channels(ip, &GameTelemetry::On { passphrase: "secret", actions: true });
        for w in apply_to_all_channels(ip, &GameTelemetry::Cleared) {
            assert!(w.user_cfg.is_ok() && w.attributes.is_ok());
        }
        assert_eq!(attr(&live, "GameTelemetryEnabled").as_deref(), Some("0"));
        assert_eq!(attr(&live, "GameTelemetryPassphrase").as_deref(), Some(""));
        assert_eq!(attr(&live, "GameTelemetryTriggerActions").as_deref(), Some("0"));
        assert_eq!(attr(&live, "GameTelemetryDebugInfo").as_deref(), Some("1"));
        let c = fs::read_to_string(sc.join("LIVE/USER.cfg")).unwrap();
        assert_eq!(c, "r_VSync = 0\nserver.game.telemetry.enabled = 0\n");
        // The setup wizard finds nothing to adopt afterwards.
        assert_eq!(adopt_passphrase(&channel_passphrases(ip)), None);
    }

    #[test]
    fn off_does_not_create_missing_user_cfg() {
        let (tmp, sc) = install();
        let live = put_attrs(&sc, "LIVE", ATTRS);
        let ip = tmp.path().to_str().unwrap();
        let w = apply_to_channel(ip, "LIVE", &GameTelemetry::Off);
        assert!(w.user_cfg.is_ok());
        assert!(!sc.join("LIVE/USER.cfg").exists(), "Off must not create USER.cfg");
        assert_eq!(attr(&live, "GameTelemetryEnabled").as_deref(), Some("0"));
    }

    #[test]
    fn channel_without_attributes_gets_user_cfg_only() {
        let (tmp, sc) = install();
        let ip = tmp.path().to_str().unwrap();
        let r = apply_to_all_channels(ip, &GameTelemetry::On { passphrase: "p", actions: false });
        for w in &r {
            assert!(w.user_cfg.is_ok());
            assert_eq!(w.attributes.as_ref().unwrap(), &MergeOutcome::Missing);
        }
        assert!(sc.join("LIVE/USER.cfg").exists());
        assert!(!sc.join("LIVE/user").exists());
    }

    #[test]
    fn apply_skips_missing_sc_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let t = GameTelemetry::On { passphrase: "p", actions: false };
        assert!(apply_to_all_channels(tmp.path().to_str().unwrap(), &t).is_empty());
    }

    #[test]
    fn channel_passphrases_live_first_and_empty_is_none() {
        let (tmp, sc) = install();
        fs::create_dir_all(sc.join("EPTU/Bin64")).unwrap();
        put_attrs(&sc, "PTU", "<Attributes Version=\"35\">\n <Attr name=\"GameTelemetryPassphrase\" value=\"ptu\"/>\n</Attributes>\n");
        put_attrs(&sc, "EPTU", "<Attributes Version=\"35\">\n <Attr name=\"GameTelemetryPassphrase\" value=\"\"/>\n</Attributes>\n");
        let got = channel_passphrases(tmp.path().to_str().unwrap());
        assert_eq!(
            got,
            vec![
                ("LIVE".to_string(), None),
                ("EPTU".to_string(), None),
                ("PTU".to_string(), Some("ptu".to_string())),
            ]
        );
    }

    fn found(v: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
        v.iter().map(|(c, p)| (c.to_string(), p.map(str::to_string))).collect()
    }

    #[test]
    fn adopt_prefers_live() {
        let f = found(&[("LIVE", Some("a")), ("PTU", Some("b"))]);
        assert_eq!(adopt_passphrase(&f), Some(("LIVE".into(), "a".into())));
    }

    #[test]
    fn adopt_skips_empty() {
        let f = found(&[("LIVE", None), ("PTU", Some("b"))]);
        assert_eq!(adopt_passphrase(&f), Some(("PTU".into(), "b".into())));
        assert_eq!(adopt_passphrase(&found(&[("LIVE", None)])), None);
    }

    #[test]
    fn disagreeing_lists_other_channels() {
        let f = found(&[("LIVE", Some("a")), ("PTU", Some("b")), ("EPTU", None)]);
        assert_eq!(disagreeing_channels(&f, "a"), vec!["PTU".to_string()]);
    }

    /// A saved file from the time telemetry was on.
    const SAVED_ON: &str = "<Attributes Version=\"35\">\n <Attr name=\"A\" value=\"saved\"/>\n <Attr name=\"GameTelemetryEnabled\" value=\"1\"/>\n <Attr name=\"GameTelemetryPassphrase\" value=\"old\"/>\n <Attr name=\"GameTelemetryTriggerActions\" value=\"1\"/>\n</Attributes>\n";

    fn telemetry_of(p: &Path) -> [Option<String>; 3] {
        [ATTR_ENABLED, ATTR_PASSPHRASE, ATTR_ACTIONS].map(|n| attr(p, n))
    }

    fn some(v: [&str; 3]) -> [Option<String>; 3] {
        v.map(|s| Some(s.to_string()))
    }

    #[test]
    fn restore_after_a_reset_keeps_telemetry_off() {
        let (tmp, sc) = install();
        let live = put_attrs(&sc, "LIVE", SAVED_ON);
        let saved = tmp.path().join("saved.xml");
        fs::write(&saved, SAVED_ON).unwrap();
        apply_to_all_channels(tmp.path().to_str().unwrap(), &GameTelemetry::Cleared);
        restore_attributes(&saved, &live).unwrap();
        assert_eq!(telemetry_of(&live), some(["0", "", "0"]));
        assert_eq!(attr(&live, "A").as_deref(), Some("saved"));
        assert_eq!(fs::read_to_string(&saved).unwrap(), SAVED_ON, "the backup is not changed");
    }

    #[test]
    fn restore_keeps_the_current_passphrase() {
        let (tmp, sc) = install();
        let live = put_attrs(&sc, "LIVE", ATTRS);
        let saved = tmp.path().join("saved.xml");
        fs::write(&saved, SAVED_ON).unwrap();
        apply_to_all_channels(tmp.path().to_str().unwrap(), &GameTelemetry::On { passphrase: "new", actions: false });
        let before = telemetry_of(&live);
        restore_attributes(&saved, &live).unwrap();
        assert_eq!(attr(&live, ATTR_PASSPHRASE).as_deref(), Some("new"));
        assert_eq!(attr(&live, ATTR_ENABLED), before[0]);
    }

    #[test]
    fn restore_without_a_live_file_is_off() {
        let tmp = tempfile::tempdir().unwrap();
        let (saved, live) = (tmp.path().join("saved.xml"), tmp.path().join("live.xml"));
        fs::write(&saved, SAVED_ON).unwrap();
        restore_attributes(&saved, &live).unwrap();
        assert_eq!(telemetry_of(&live), some(["0", "", "0"]));
    }

    #[test]
    fn restore_without_telemetry_values_is_an_exact_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let (saved, live) = (tmp.path().join("saved.xml"), tmp.path().join("live.xml"));
        let plain = "<Attributes Version=\"35\">\n <Attr name=\"A\" value=\"1\"/>\n</Attributes>\n";
        fs::write(&saved, plain).unwrap();
        restore_attributes(&saved, &live).unwrap();
        assert_eq!(fs::read_to_string(&live).unwrap(), plain);
    }

    #[test]
    fn comparison_ignores_telemetry_values_only() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (tmp.path().join("a.xml"), tmp.path().join("b.xml"));
        fs::write(&a, SAVED_ON).unwrap();
        fs::write(&b, "<Attributes Version=\"36\">\n <Attr name=\"A\" value=\"saved\"/>\n</Attributes>\n").unwrap();
        assert!(equal_except_telemetry(&a, &b));
        fs::write(&b, SAVED_ON.replace("saved", "other")).unwrap();
        assert!(!equal_except_telemetry(&a, &b));
        assert!(!equal_except_telemetry(&a, &tmp.path().join("gone.xml")));
    }
}
