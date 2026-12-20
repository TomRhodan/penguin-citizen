//! Per-launch-profile Cockpit switch: pure logic on top of `deck.json`.
// Wired into commands in later phase-2 tasks; remove this allow then.
#![allow(dead_code)]

use crate::deck::settings::DeckSettings;

/// Old `config.json` telemetry fields, passed in so this module stays free of
/// config loading.
#[derive(Clone, Default)]
pub struct Legacy {
    pub telemetry_enabled: bool,
    pub passphrase: Option<String>,
}

impl std::fmt::Debug for Legacy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Legacy")
            .field("telemetry_enabled", &self.telemetry_enabled)
            .field("passphrase", &self.passphrase.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

/// Whether the Cockpit is on for `active_profile_id` (missing id = off).
pub fn effective(s: &DeckSettings, active_profile_id: &str) -> bool {
    s.profiles.get(active_profile_id).copied().unwrap_or(false)
}

/// One-time migration from the old global switch. Returns true if `s` changed.
pub fn migrate(s: &mut DeckSettings, legacy: &Legacy, active_profile_id: &str) -> bool {
    if s.legacy_migrated {
        return false;
    }
    s.legacy_migrated = true;
    if s.passphrase.is_none() {
        s.passphrase = legacy.passphrase.clone();
    }
    if (legacy.telemetry_enabled || s.enabled) && s.profiles.is_empty() {
        s.profiles.insert(active_profile_id.to_string(), true);
        if s.passphrase.is_some() {
            s.setup_done = true;
        }
    }
    s.enabled = false;
    true
}

/// Drops entries of deleted profiles. Returns true if anything was removed.
pub fn prune(s: &mut DeckSettings, existing_ids: &[String]) -> bool {
    let len = s.profiles.len();
    s.profiles.retain(|id, _| existing_ids.contains(id));
    s.profiles.len() != len
}

/// Copies the switch of `from` to `to` (a missing source means off).
pub fn copy_profile(s: &mut DeckSettings, from: &str, to: &str) {
    let v = effective(s, from);
    s.profiles.insert(to.to_string(), v);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::settings::DeckSettings;

    fn legacy(on: bool, pass: Option<&str>) -> Legacy {
        Legacy { telemetry_enabled: on, passphrase: pass.map(str::to_string) }
    }

    #[test]
    fn missing_profile_is_off() {
        assert!(!effective(&DeckSettings::default(), "p1"));
    }

    #[test]
    fn effective_reads_map() {
        let mut s = DeckSettings::default();
        s.profiles.insert("p1".into(), true);
        s.profiles.insert("p2".into(), false);
        assert!(effective(&s, "p1"));
        assert!(!effective(&s, "p2"));
    }

    #[test]
    fn migrate_copies_passphrase_from_config() {
        let mut s = DeckSettings::default();
        assert!(migrate(&mut s, &legacy(false, Some("abc123")), "active"));
        assert_eq!(s.passphrase.as_deref(), Some("abc123"));
    }

    #[test]
    fn migrate_keeps_existing_deck_passphrase() {
        let mut s = DeckSettings { passphrase: Some("aaa".into()), ..DeckSettings::default() };
        migrate(&mut s, &legacy(false, Some("bbb")), "active");
        assert_eq!(s.passphrase.as_deref(), Some("aaa"));
    }

    #[test]
    fn migrate_turns_on_active_profile_when_telemetry_was_on() {
        let mut s = DeckSettings::default();
        assert!(migrate(&mut s, &legacy(true, Some("abc")), "active"));
        assert_eq!(s.profiles.get("active"), Some(&true));
        assert!(s.setup_done);
    }

    #[test]
    fn migrate_turns_on_active_profile_when_deck_was_on() {
        let mut s = DeckSettings { enabled: true, ..DeckSettings::default() };
        assert!(migrate(&mut s, &legacy(false, Some("abc")), "active"));
        assert_eq!(s.profiles.get("active"), Some(&true));
        assert!(s.setup_done);
    }

    #[test]
    fn migrate_clears_old_deck_enabled() {
        let mut s = DeckSettings { enabled: true, ..DeckSettings::default() };
        migrate(&mut s, &legacy(false, None), "active");
        assert!(!s.enabled);
    }

    #[test]
    fn migrate_is_idempotent() {
        let mut s = DeckSettings::default();
        assert!(migrate(&mut s, &legacy(true, Some("abc")), "active"));
        let after = s.clone();
        assert!(!migrate(&mut s, &legacy(true, Some("abc")), "active"));
        assert_eq!(s, after);
    }

    #[test]
    fn migrate_without_old_use_only_marks_migrated() {
        let mut s = DeckSettings::default();
        assert!(migrate(&mut s, &Legacy::default(), "active"));
        assert!(!s.setup_done);
        assert!(s.profiles.is_empty());
        assert_eq!(s, DeckSettings { legacy_migrated: true, ..DeckSettings::default() });
    }

    #[test]
    fn migrate_does_not_refire_after_profiles_emptied() {
        let mut s = DeckSettings::default();
        assert!(migrate(&mut s, &legacy(true, Some("abc")), "active"));
        s.profiles.clear();
        assert!(!migrate(&mut s, &legacy(true, Some("abc")), "active"));
        assert!(s.profiles.is_empty());
    }

    #[test]
    fn legacy_debug_redacts_passphrase() {
        let dbg = format!("{:?}", legacy(true, Some("topsecretpass")));
        assert!(!dbg.contains("topsecretpass"), "{dbg}");
        assert!(dbg.contains("<redacted>"));
    }

    #[test]
    fn prune_removes_deleted_profiles() {
        let mut s = DeckSettings::default();
        s.profiles.insert("a".into(), true);
        s.profiles.insert("b".into(), false);
        assert!(prune(&mut s, &["a".to_string()]));
        assert!(s.profiles.contains_key("a") && !s.profiles.contains_key("b"));
        assert!(!prune(&mut s, &["a".to_string()]));
    }

    #[test]
    fn copy_profile_copies_value() {
        let mut s = DeckSettings::default();
        s.profiles.insert("a".into(), true);
        copy_profile(&mut s, "a", "b");
        assert_eq!(s.profiles.get("b"), Some(&true));
    }

    #[test]
    fn copy_profile_missing_source_is_off() {
        let mut s = DeckSettings::default();
        s.profiles.insert("b".into(), true);
        copy_profile(&mut s, "a", "b");
        assert!(!effective(&s, "b"));
    }
}
