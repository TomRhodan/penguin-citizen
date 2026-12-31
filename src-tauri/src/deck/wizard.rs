//! Setup wizard backend: inspects the game's telemetry settings and applies
//! the Cockpit setup (one passphrase for every channel, backups first).
//!
//! `cockpit_wizard_check` never writes. `cockpit_wizard_apply` refuses while
//! Star Citizen runs and never logs the passphrase.

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::cockpit::{active_profile, apply_effective, cockpit_state, game_running, CockpitState};
use super::commands::{code, DeckManager};
use super::settings::DeckSettings;
use crate::config;
use crate::sc_config::profiles::backup_profile;
use crate::sc_config::{backup_version_dir, sc_base_dir, user_cfg_path};
use crate::telemetry::commands::demo_active;
use crate::telemetry::game_settings::{
    adopt_passphrase, apply_to_channel, attributes_path, channel_passphrases, disagreeing_channels, ChannelWrite,
    GameTelemetry,
};
use crate::telemetry::user_cfg::list_channels;
use crate::util::expand_tilde;

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PassSource {
    /// The app already has a passphrase.
    App,
    /// Only the game's files have one (it would be adopted).
    Game,
    None,
}

/// Not `Debug`: carries the passphrase.
#[derive(Serialize)]
pub struct PassphraseInfo {
    pub source: PassSource,
    /// What "Behalten" would keep: the app's value, else the adopted one.
    pub value: Option<String>,
    /// Channel the value was adopted from (`source == Game`).
    pub adopted_from: Option<String>,
    /// Channels whose passphrase differs from `value`.
    pub disagreeing: Vec<String>,
}

#[derive(Serialize)]
pub struct WizardCheck {
    pub install_found: bool,
    pub channels: Vec<String>,
    pub game_running: bool,
    pub passphrase: PassphraseInfo,
    pub actions_enabled: bool,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ChannelReport {
    pub channel: String,
    pub ok: bool,
    pub backup_id: Option<String>,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct WizardApplyResult {
    pub channels: Vec<ChannelReport>,
    pub state: CockpitState,
    /// Snake_case code when the game files were written but saving the
    /// settings or applying them failed. The reports are still valid.
    pub error: Option<String>,
}

/// The passphrase all channels end up with. `rotate` always generates a new
/// one; otherwise the app's value wins, then the first channel's, then a new one.
fn choose_passphrase(
    app: Option<&str>,
    found: &[(String, Option<String>)],
    rotate: bool,
    fresh: impl FnOnce() -> String,
) -> String {
    if rotate {
        return fresh();
    }
    if let Some(p) = app.filter(|p| !p.is_empty()) {
        return p.to_string();
    }
    adopt_passphrase(found).map(|(_, p)| p).unwrap_or_else(fresh)
}

fn fresh_passphrase() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Whether a profile backup really holds `attributes.xml` when the channel has
/// one: `backup_profile` only warns when a copy fails and still returns `Ok`.
fn backup_complete(files: &[String], attributes_exists: bool) -> Result<(), String> {
    if attributes_exists && !files.iter().any(|f| f == "attributes.xml") {
        Err("attributes.xml was not copied into the backup".to_string())
    } else {
        Ok(())
    }
}

/// Copies the channel's `USER.cfg` (if any) into the backup folder as
/// `USER.cfg`. A missing file is fine; a failing copy is a backup failure.
fn backup_user_cfg(src: &Path, backup_dir: &Path) -> Result<(), String> {
    if !src.is_file() {
        return Ok(());
    }
    std::fs::copy(src, backup_dir.join("USER.cfg"))
        .map(|_| ())
        .map_err(|e| format!("USER.cfg not copied into the backup: {e}"))
}

/// A channel is backed up before the wizard writes it when it has either game
/// file the wizard changes; a channel with neither has nothing to back up.
fn backup_needed(has_attributes: bool, has_user_cfg: bool) -> bool {
    has_attributes || has_user_cfg
}

/// Backup of one channel before the wizard writes it: the profile backup
/// (`attributes.xml` must be in it when the channel has one) plus `USER.cfg`.
/// Returns the backup id.
async fn backup_channel(install: &str, channel: &str, has_attributes: bool) -> Result<String, String> {
    let info = backup_profile(
        install.to_string(),
        channel.to_string(),
        Some("pre-cockpit".into()),
        Some("Vor Tablet-Einrichtung".into()),
    )
    .await?;
    backup_complete(&info.files, has_attributes)?;
    let dir = backup_version_dir(channel)?.join(&info.id);
    backup_user_cfg(&user_cfg_path(&sc_base_dir(install, channel)?), &dir)?;
    Ok(info.id)
}

/// One channel's report. `backup` is `Ok(None)` for a channel without
/// `attributes.xml` and `USER.cfg` (nothing to back up). A failed backup skips the write:
/// `write` is only called when the backup did not fail.
fn report_for(channel: &str, backup: Result<Option<String>, String>, write: impl FnOnce() -> ChannelWrite) -> ChannelReport {
    let backup_id = match backup {
        Ok(id) => id,
        Err(e) => {
            return ChannelReport {
                channel: channel.to_string(),
                ok: false,
                backup_id: None,
                error: Some(format!("backup failed: {e}")),
            }
        }
    };
    let w = write();
    let error = match (&w.user_cfg, &w.attributes) {
        (Err(e), _) => Some(format!("USER.cfg: {e}")),
        (_, Err(e)) => Some(format!("attributes.xml: {e}")),
        _ => None,
    };
    ChannelReport { channel: channel.to_string(), ok: error.is_none(), backup_id, error }
}

/// Commits the wizard's result into `s` — passphrase, actions, setup_done and
/// the active profile's switch together — but only if at least one channel was
/// written. Returns whether anything was committed (`false`: `s` is untouched).
fn commit_settings(
    s: &mut DeckSettings,
    reports: &[ChannelReport],
    passphrase: &str,
    actions: bool,
    profile_id: &str,
) -> bool {
    if !reports.iter().any(|r| r.ok) {
        return false;
    }
    s.passphrase = Some(passphrase.to_string());
    s.actions_enabled = actions;
    s.setup_done = true;
    if !profile_id.is_empty() {
        s.profiles.insert(profile_id.to_string(), true);
    }
    true
}

/// The configured install folder with `~` expanded; `None` when none is set.
pub(super) async fn install_path() -> Option<String> {
    match config::load_config().await {
        Ok(Some(cfg)) if !cfg.install_path.trim().is_empty() => Some(expand_tilde(&cfg.install_path)),
        _ => None,
    }
}

#[tauri::command]
pub async fn cockpit_wizard_check(app: AppHandle) -> Result<WizardCheck, String> {
    let settings = app.state::<DeckManager>().settings_store().get();
    let install = install_path().await;
    let install_found = install.as_deref().is_some_and(|p| std::path::Path::new(p).is_dir());
    let (channels, found) = match install.as_deref().filter(|_| install_found) {
        Some(ip) => (list_channels(ip), channel_passphrases(ip)),
        None => (Vec::new(), Vec::new()),
    };
    let app_pass = settings.passphrase.clone().filter(|p| !p.is_empty());
    let (source, value, adopted_from) = match (&app_pass, adopt_passphrase(&found)) {
        (Some(p), _) => (PassSource::App, Some(p.clone()), None),
        (None, Some((ch, p))) => (PassSource::Game, Some(p), Some(ch)),
        (None, None) => (PassSource::None, None, None),
    };
    let disagreeing = value.as_deref().map(|v| disagreeing_channels(&found, v)).unwrap_or_default();
    Ok(WizardCheck {
        install_found,
        channels,
        game_running: game_running().await,
        passphrase: PassphraseInfo { source, value, adopted_from, disagreeing },
        actions_enabled: settings.actions_enabled,
    })
}

#[tauri::command]
pub async fn cockpit_wizard_apply(app: AppHandle, rotate: bool, actions: bool) -> Result<WizardApplyResult, String> {
    if demo_active() {
        return Err(code("demo_mode", "wizard writes real game files"));
    }
    if game_running().await {
        return Err(code("game_running", "wizard apply"));
    }
    let install = install_path().await.ok_or_else(|| code("no_install", "no install path"))?;
    let channels = list_channels(&install);
    if channels.is_empty() {
        return Err(code("no_channels", &install));
    }

    let deck = app.state::<DeckManager>();
    let found = channel_passphrases(&install);
    let passphrase = choose_passphrase(deck.settings_store().get().passphrase.as_deref(), &found, rotate, fresh_passphrase);
    // The game may have started while we read files: check again before any write.
    if game_running().await {
        return Err(code("game_running", "wizard apply, game started meanwhile"));
    }

    let telemetry = GameTelemetry::On { passphrase: &passphrase, actions };
    let mut reports = Vec::with_capacity(channels.len());
    for channel in &channels {
        let has_attributes = attributes_path(&install, channel).map(|p| p.is_file()).unwrap_or(false);
        let has_user_cfg = sc_base_dir(&install, channel).map(|d| user_cfg_path(&d).is_file()).unwrap_or(false);
        let backup = if backup_needed(has_attributes, has_user_cfg) {
            backup_channel(&install, channel, has_attributes).await.map(Some)
        } else {
            Ok(None)
        };
        let report = report_for(channel, backup, || apply_to_channel(&install, channel, &telemetry));
        if let Some(e) = &report.error {
            log::warn!("cockpit wizard: channel {channel} not fully written: {e}");
        }
        reports.push(report);
    }

    // Persist only after game files were written, so deck.json never holds a
    // passphrase the game doesn't know.
    let (profile_id, _) = active_profile().await;
    let store = deck.settings_store();
    let mut error = None;
    if commit_settings(&mut store.get(), &reports, &passphrase, actions, &profile_id) {
        match store.update(|s| commit_settings(s, &reports, &passphrase, actions, &profile_id)) {
            Ok(_) => match apply_effective(&app).await {
                Ok(_) => {}
                Err(e) => error = Some(code("apply_failed", e)),
            },
            Err(e) => error = Some(code("settings_save_failed", e)),
        }
    }
    log::info!(
        "cockpit wizard: applied (rotate = {rotate}, actions = {actions}), {}/{} channel(s) ok",
        reports.iter().filter(|r| r.ok).count(),
        reports.len()
    );
    let state = cockpit_state(&app).await?;
    Ok(WizardApplyResult { channels: reports, state, error })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sc_config::versions::MergeOutcome;
    use std::cell::Cell;

    fn found(v: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
        v.iter().map(|(c, p)| (c.to_string(), p.map(str::to_string))).collect()
    }

    #[test]
    fn rotate_always_fresh() {
        let f = found(&[("LIVE", Some("live"))]);
        assert_eq!(choose_passphrase(Some("app"), &f, true, || "new".into()), "new");
    }

    #[test]
    fn keep_prefers_app_value() {
        let f = found(&[("LIVE", Some("live")), ("PTU", Some("ptu"))]);
        assert_eq!(choose_passphrase(Some("app"), &f, false, || "new".into()), "app");
    }

    #[test]
    fn keep_adopts_live_when_app_empty() {
        let f = found(&[("LIVE", Some("live")), ("PTU", Some("ptu"))]);
        assert_eq!(choose_passphrase(None, &f, false, || "new".into()), "live");
        assert_eq!(choose_passphrase(Some(""), &f, false, || "new".into()), "live");
    }

    #[test]
    fn nothing_anywhere_generates() {
        let f = found(&[("LIVE", None)]);
        assert_eq!(choose_passphrase(None, &f, false, || "new".into()), "new");
        assert_eq!(choose_passphrase(None, &[], false, || "new".into()), "new");
    }

    fn write(user_cfg: Result<(), String>, attributes: Result<MergeOutcome, String>) -> ChannelWrite {
        ChannelWrite { channel: "LIVE".into(), user_cfg, attributes }
    }

    #[test]
    fn failed_backup_skips_channel() {
        let called = Cell::new(false);
        let r = report_for("LIVE", Err("disk full".into()), || {
            called.set(true);
            write(Ok(()), Ok(MergeOutcome::Written))
        });
        assert!(!called.get(), "write must not run after a failed backup");
        assert!(!r.ok);
        assert_eq!(r.backup_id, None);
        assert!(r.error.unwrap().contains("disk full"));
    }

    #[test]
    fn user_cfg_ok_attributes_missing_is_ok() {
        let r = report_for("LIVE", Ok(None), || write(Ok(()), Ok(MergeOutcome::Missing)));
        assert_eq!(r, ChannelReport { channel: "LIVE".into(), ok: true, backup_id: None, error: None });
    }

    #[test]
    fn attributes_error_is_reported() {
        let r = report_for("LIVE", Ok(Some("2026-01-01T00-00-00".into())), || {
            write(Ok(()), Err("unparsable".into()))
        });
        assert!(!r.ok);
        assert_eq!(r.backup_id.as_deref(), Some("2026-01-01T00-00-00"));
        assert!(r.error.unwrap().contains("unparsable"));
    }

    fn rep(ok: bool) -> ChannelReport {
        ChannelReport { channel: "LIVE".into(), ok, backup_id: None, error: None }
    }

    #[test]
    fn all_channels_failed_leaves_settings_untouched() {
        let mut s = DeckSettings::default();
        let before = s.clone();
        assert!(!commit_settings(&mut s, &[rep(false), rep(false)], "pw", true, "p1"));
        assert!(!commit_settings(&mut s, &[], "pw", true, "p1"));
        assert!(s == before);
    }

    #[test]
    fn one_channel_ok_commits_all_fields_together() {
        let mut s = DeckSettings::default();
        assert!(commit_settings(&mut s, &[rep(false), rep(true)], "pw", true, "p1"));
        assert_eq!(s.passphrase.as_deref(), Some("pw"));
        assert!(s.actions_enabled && s.setup_done);
        assert_eq!(s.profiles.get("p1"), Some(&true));
    }

    fn files(v: &[&str]) -> Vec<String> {
        v.iter().map(|f| f.to_string()).collect()
    }

    #[test]
    fn backup_without_attributes_copy_is_a_failure() {
        // backup_profile only warns when copying attributes.xml fails
        let err = backup_complete(&files(&["actionmaps.xml", "profile.xml"]), true).unwrap_err();
        assert!(err.contains("attributes.xml"), "{err}");
        assert_eq!(backup_complete(&files(&["actionmaps.xml", "attributes.xml"]), true), Ok(()));
        // nothing to copy: nothing missing
        assert_eq!(backup_complete(&[], false), Ok(()));
    }

    #[test]
    fn backup_when_either_game_file_exists() {
        assert!(backup_needed(true, false));
        assert!(backup_needed(false, true));
        assert!(backup_needed(true, true));
        assert!(!backup_needed(false, false));
    }

    #[test]
    fn user_cfg_is_copied_into_the_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("USER.cfg");
        let dir = tmp.path().join("backup");
        std::fs::create_dir_all(&dir).unwrap();
        // missing USER.cfg: nothing to back up
        assert_eq!(backup_user_cfg(&src, &dir), Ok(()));
        assert!(!dir.join("USER.cfg").exists());
        std::fs::write(&src, "r.graphicsRenderer = 1\n").unwrap();
        assert_eq!(backup_user_cfg(&src, &dir), Ok(()));
        assert_eq!(std::fs::read_to_string(dir.join("USER.cfg")).unwrap(), "r.graphicsRenderer = 1\n");
    }

    #[test]
    fn failed_user_cfg_copy_is_a_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("USER.cfg");
        std::fs::write(&src, "x = 1\n").unwrap();
        let err = backup_user_cfg(&src, &tmp.path().join("no-such-dir")).unwrap_err();
        assert!(err.contains("USER.cfg"), "{err}");
    }

    #[test]
    fn user_cfg_error_is_reported() {
        let r = report_for("PTU", Ok(None), || write(Err("ro".into()), Ok(MergeOutcome::Written)));
        assert!(!r.ok);
        assert!(r.error.unwrap().starts_with("USER.cfg"));
    }
}
