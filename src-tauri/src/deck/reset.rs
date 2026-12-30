//! Undoes the Cockpit setup: turns telemetry off in the game files of every
//! channel, removes the passphrase there, and clears the app side (switches,
//! paired devices, passphrase).
//!
//! No backup is made: it would keep a copy of the passphrase the user removes.

use std::path::Path;

use tauri::{AppHandle, Manager};

use super::cockpit::{apply_effective, game_running, CockpitState};
use super::commands::{code, DeckManager};
use super::settings::DeckSettings;
use super::wizard::install_path;
use crate::telemetry::commands::demo_active;
use crate::telemetry::game_settings::{apply_to_channel, ChannelWrite, GameTelemetry};
use crate::telemetry::user_cfg::list_channel_folders;

/// Whether every channel's game files were cleaned. Failures are logged. No
/// channels means there is nothing to clean.
fn all_written(writes: &[ChannelWrite]) -> bool {
    let mut ok = true;
    for w in writes {
        if let Err(e) = &w.user_cfg {
            log::warn!("cockpit reset: USER.cfg for {} not updated: {e}", w.channel);
            ok = false;
        }
        if let Err(e) = &w.attributes {
            log::warn!("cockpit reset: attributes.xml for {} not updated: {e}", w.channel);
            ok = false;
        }
    }
    ok
}

/// Cleans the game files. A configured install folder that is not there (e.g.
/// an unmounted drive) counts as a failure: its files may still hold the passphrase.
fn clean_game_files(install: Option<&str>) -> bool {
    match install {
        None => true,
        Some(path) if !Path::new(path).is_dir() => {
            log::warn!("cockpit reset: install folder not found, game settings not written");
            false
        }
        Some(path) => match list_channel_folders(path) {
            Ok(channels) => {
                let writes: Vec<_> =
                    channels.iter().map(|ch| apply_to_channel(path, ch, &GameTelemetry::Cleared)).collect();
                all_written(&writes)
            }
            Err(e) => {
                log::warn!("cockpit reset: {e}");
                false
            }
        },
    }
}

/// Turns every switch off. The setup itself is only forgotten when the game
/// files are clean (`game_ok`): otherwise it stays, so the user can retry and
/// the launch hook still writes "off". The network settings are kept.
fn clear_settings(s: &mut DeckSettings, game_ok: bool) {
    s.enabled = false;
    s.actions_enabled = false;
    s.profiles.clear();
    // The old config.json passphrase must not come back at the next start.
    s.legacy_migrated = true;
    if game_ok {
        s.passphrase = None;
        s.setup_done = false;
    }
}

/// The "Turn off and reset" button. Refused while the game runs, because the
/// game overwrites its settings when it exits.
#[tauri::command]
pub async fn cockpit_reset(app: AppHandle) -> Result<CockpitState, String> {
    if demo_active() {
        return Err(code("demo_mode", "reset writes real game files"));
    }
    let install = install_path().await;
    if game_running().await {
        return Err(code("game_running", "cockpit reset"));
    }
    let mut game_ok = clean_game_files(install.as_deref());
    if game_ok {
        let forgotten = crate::config::config_file_path()
            .map_or(Ok(()), |path| crate::config::forget_legacy_passphrase(Path::new(&path)));
        if let Err(e) = forgotten {
            log::warn!("cockpit reset: old passphrase not removed: {e}");
            game_ok = false;
        }
    }

    let deck = app.state::<DeckManager>();
    deck.hub().revoke_all_devices().map_err(|e| code("settings_save_failed", e))?;
    deck.settings_store()
        .update(|s| clear_settings(s, game_ok))
        .map_err(|e| code("settings_save_failed", e))?;
    deck.hub().notify_settings_changed();
    let state = apply_effective(&app).await.map_err(|e| code("apply_failed", e))?;
    log::info!("cockpit reset: done (game files clean = {game_ok})");
    if game_ok {
        Ok(state)
    } else {
        Err(code("reset_incomplete", "not every game file was written"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sc_config::versions::MergeOutcome;

    fn set_up() -> DeckSettings {
        let mut s = DeckSettings {
            actions_enabled: true,
            port: 4000,
            public_host: Some("deck.example.com".into()),
            passphrase: Some("secret".into()),
            setup_done: true,
            ..DeckSettings::default()
        };
        s.profiles.insert("p1".into(), true);
        s.profiles.insert("p2".into(), true);
        s
    }

    fn write(user_cfg: Result<(), String>, attributes: Result<MergeOutcome, String>) -> ChannelWrite {
        ChannelWrite { channel: "LIVE".into(), user_cfg, attributes }
    }

    #[test]
    fn clear_forgets_setup_but_keeps_network() {
        let mut s = set_up();
        clear_settings(&mut s, true);
        let expected = DeckSettings {
            port: 4000,
            public_host: Some("deck.example.com".into()),
            legacy_migrated: true,
            ..DeckSettings::default()
        };
        assert_eq!(s, expected);
    }

    #[test]
    fn failed_game_files_keep_setup_for_a_retry() {
        let mut s = set_up();
        clear_settings(&mut s, false);
        assert!(s.setup_done);
        assert_eq!(s.passphrase.as_deref(), Some("secret"));
        assert!(s.profiles.is_empty());
        assert!(!s.actions_enabled);
    }

    #[test]
    fn missing_files_are_fine_but_errors_are_not() {
        assert!(all_written(&[]));
        assert!(all_written(&[write(Ok(()), Ok(MergeOutcome::Missing))]));
        assert!(!all_written(&[write(Err("denied".into()), Ok(MergeOutcome::Written))]));
        assert!(!all_written(&[write(Ok(()), Err("unparsable".into()))]));
    }

    #[test]
    fn missing_install_folder_is_a_failure() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(clean_game_files(None));
        assert!(clean_game_files(tmp.path().to_str()));
        assert!(!clean_game_files(tmp.path().join("gone").to_str()));
    }

    #[test]
    fn every_folder_with_settings_is_cleaned() {
        let tmp = tempfile::tempdir().unwrap();
        let sc = tmp.path().join("drive_c/Program Files/Roberts Space Industries/StarCitizen");
        std::fs::create_dir_all(sc.join("PTU")).unwrap(); // no Bin64, no Data.p4k
        std::fs::write(sc.join("PTU/USER.cfg"), "server.game.telemetry.passphrase = pw\n").unwrap();
        assert!(clean_game_files(tmp.path().to_str()));
        assert!(!std::fs::read_to_string(sc.join("PTU/USER.cfg")).unwrap().contains("pw"));
    }

    #[test]
    fn a_game_folder_on_a_missing_drive_is_a_failure() {
        for link in ["StarCitizen", "StarCitizen/LIVE"] {
            let tmp = tempfile::tempdir().unwrap();
            let link = tmp.path().join("drive_c/Program Files/Roberts Space Industries").join(link);
            std::fs::create_dir_all(link.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink("/does/not/exist", &link).unwrap();
            assert!(!clean_game_files(tmp.path().to_str()), "{}", link.display());
        }
    }
}
