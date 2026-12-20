//! The Cockpit switch per launch profile: turns the telemetry client and the
//! LAN server on or off from the active profile, and decides what the launch
//! hook writes into the game files.
//!
//! Every entry point (app start, the switch, profile changes, the wizard)
//! calls [`apply_effective`]. It is serialized by [`CockpitControl`]'s
//! `last_applied` lock, which is held for the whole apply.
//!
//! Lock order: `CockpitControl::last_applied` (tokio) → `DeckManager`'s
//! server lock (tokio, inside `apply_server`) → `TelemetryManager`'s
//! `control` → `last` → session watch. Deck commands never take
//! `last_applied` while holding the server lock, and no
//! `watch::Receiver::borrow()` guard is held here at all.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::commands::{apply_and_emit, code, DeckManager, DeckState};
use super::profile_switch::{self, Legacy};
use crate::config;
use crate::deck::settings::DeckSettings;
use crate::installer::star_citizen_running;
use crate::sc_config::versions::MergeOutcome;
use crate::telemetry::commands::demo_active;
use crate::telemetry::game_settings::{ChannelWrite, GameTelemetry};
use crate::telemetry::{TelemetryManager, TelemetryStatus};

/// Event carrying [`CockpitState`] after every apply.
pub const EVENT_COCKPIT_STATE: &str = "cockpit-state";

/// What was last applied: (on, passphrase). The passphrase is `None` while off.
type Applied = (bool, Option<String>);

/// Everything the Starten card and the Cockpit settings tab render.
#[derive(Serialize, Clone)]
pub struct CockpitState {
    pub setup_done: bool,
    /// Demo mode (`deck-demo` + `PENGUIN_DECK_DEMO=1`): the switch works without setup.
    pub demo: bool,
    pub profile_id: String,
    pub profile_name: String,
    /// The switch of the active profile.
    pub enabled: bool,
    pub actions_enabled: bool,
    pub game_running: bool,
    /// The switch changed while the game ran: it takes effect at the next game start.
    pub pending_restart: bool,
    pub telemetry: TelemetryStatus,
    pub deck: DeckState,
}

/// Cockpit apply state, held in Tauri state.
#[derive(Default)]
pub struct CockpitControl {
    /// What the last apply turned on. Its lock serializes every apply and
    /// every server restart that depends on the switch (see the module doc).
    last_applied: tokio::sync::Mutex<Option<Applied>>,
    /// Set when the switch changed while the game ran.
    pending_restart: AtomicBool,
}

/// Whether an apply has anything to do: the switch or passphrase changed, or
/// the server does not match the switch.
fn needs_apply(last: &Option<Applied>, now: &Applied, server_ok: bool) -> bool {
    last.as_ref() != Some(now) || now.0 != server_ok
}

/// What the launch hook writes into the game files for the active profile.
/// `None` leaves them alone: never set up (off), or on without a passphrase.
fn launch_action<'a>(settings: &'a DeckSettings, active_id: &str, demo: bool) -> Option<GameTelemetry<'a>> {
    if profile_switch::effective(settings, active_id, demo) {
        match settings.passphrase.as_deref() {
            Some(passphrase) => Some(GameTelemetry::On {
                passphrase,
                actions: settings.actions_enabled,
            }),
            None => {
                log::warn!("cockpit: switch on but no passphrase stored; game settings not written");
                None
            }
        }
    } else if settings.setup_done {
        Some(GameTelemetry::Off)
    } else {
        None
    }
}

/// Whether the switch may be set to `enabled`: turning on needs the finished
/// setup (the caller skips this check in demo mode).
fn enable_allowed(settings: &DeckSettings, enabled: bool) -> Result<(), &'static str> {
    if enabled && !settings.setup_done {
        Err("setup_required")
    } else {
        Ok(())
    }
}

/// The switch is stored per profile: without an active profile there is nowhere to store it.
fn require_profile(profile_id: &str) -> Result<(), &'static str> {
    if profile_id.is_empty() {
        Err("no_profile")
    } else {
        Ok(())
    }
}

/// Launch-log lines for what the launch hook wrote, one per channel.
fn launch_note_lines(on: bool, writes: &[ChannelWrite]) -> Vec<String> {
    if writes.is_empty() {
        return vec!["Telemetry:  skipped (no game channel folder found)".to_string()];
    }
    let mut lines = vec![format!(
        "Telemetry:  {} - game settings per channel:",
        if on { "on" } else { "off" }
    )];
    for w in writes {
        let user_cfg = match &w.user_cfg {
            Ok(()) => "USER.cfg ok".to_string(),
            Err(e) => format!("USER.cfg skipped ({e})"),
        };
        let attributes = match &w.attributes {
            Ok(MergeOutcome::Written) => "attributes.xml updated".to_string(),
            Ok(MergeOutcome::Unchanged) => "attributes.xml unchanged".to_string(),
            Ok(MergeOutcome::Missing) => "attributes.xml skipped (not present)".to_string(),
            Err(e) => format!("attributes.xml skipped ({e})"),
        };
        lines.push(format!("            {}: {user_cfg}, {attributes}", w.channel));
    }
    lines
}

/// The launch hook: writes the active profile's telemetry settings into every
/// channel. Never fails; returns the launch-log lines (empty = nothing to say).
pub fn write_game_settings_for_launch(install_path: &str, cfg: &config::AppConfig) -> Vec<String> {
    let settings = crate::deck::settings::load();
    let active = cfg.active_launch_profile_id.as_str();
    // Demo mode may test the switch without setup, but never writes real game
    // files on its behalf (like the wizard, which refuses in demo mode).
    let demo = false;
    let Some(action) = launch_action(&settings, active, demo) else {
        return if profile_switch::effective(&settings, active, demo) {
            vec!["Telemetry:  skipped (no passphrase set)".to_string()]
        } else {
            Vec::new()
        };
    };
    if star_citizen_running() {
        log::warn!("cockpit: Star Citizen already runs; game settings not written");
        return vec!["Telemetry:  skipped (Star Citizen is already running)".to_string()];
    }
    let on = matches!(action, GameTelemetry::On { .. });
    let writes = crate::telemetry::game_settings::apply_to_all_channels(install_path, &action);
    for w in &writes {
        if let Err(e) = &w.user_cfg {
            log::warn!("cockpit: USER.cfg for {} not updated: {e}", w.channel);
        }
        if let Err(e) = &w.attributes {
            log::warn!("cockpit: attributes.xml for {} not updated: {e}", w.channel);
        }
    }
    log::info!("cockpit: game telemetry {} written for {} channel(s)", if on { "on" } else { "off" }, writes.len());
    launch_note_lines(on, &writes)
}

/// The active profile from `config.json`: (id, name). Empty without a config.
pub(crate) async fn active_profile() -> (String, String) {
    match config::load_config().await {
        Ok(Some(cfg)) => {
            let name = cfg
                .launch_profiles
                .iter()
                .find(|p| p.id == cfg.active_launch_profile_id)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            (cfg.active_launch_profile_id, name)
        }
        Ok(None) => (String::new(), String::new()),
        Err(e) => {
            log::warn!("cockpit: config not loaded: {e}");
            (String::new(), String::new())
        }
    }
}

/// The switch state wanted for `settings` and the active profile.
fn desired(settings: &DeckSettings, profile_id: &str, demo: bool) -> Applied {
    if profile_switch::effective(settings, profile_id, demo) {
        (true, settings.passphrase.clone())
    } else {
        (false, None)
    }
}

pub(crate) async fn game_running() -> bool {
    tokio::task::spawn_blocking(star_citizen_running).await.unwrap_or(false)
}

/// The current state. Clears the pending-restart flag once the game is gone.
pub async fn cockpit_state(app: &AppHandle) -> Result<CockpitState, String> {
    let (profile_id, profile_name) = active_profile().await;
    Ok(build_state(app, profile_id, profile_name).await)
}

async fn build_state(app: &AppHandle, profile_id: String, profile_name: String) -> CockpitState {
    let deck = app.state::<DeckManager>();
    let control = app.state::<CockpitControl>();
    let settings = deck.settings_store().get();
    let game_running = game_running().await;
    if !game_running {
        control.pending_restart.store(false, Ordering::Relaxed);
    }
    let demo = demo_active();
    CockpitState {
        setup_done: settings.setup_done,
        demo,
        enabled: profile_switch::effective(&settings, &profile_id, demo),
        actions_enabled: settings.actions_enabled,
        profile_id,
        profile_name,
        game_running,
        pending_restart: game_running && control.pending_restart.load(Ordering::Relaxed),
        telemetry: app.state::<TelemetryManager>().status(),
        deck: deck.state(),
    }
}

/// Turns telemetry and the LAN server on or off from the active profile's
/// switch. Does nothing when nothing changed, so connected tablets stay
/// connected; restarts telemetry only when (on, passphrase) changed. In demo
/// mode telemetry is left to the mock; the server still follows the switch.
pub async fn apply_effective(app: &AppHandle) -> Result<CockpitState, String> {
    let control = app.state::<CockpitControl>();
    let deck = app.state::<DeckManager>();
    let (profile_id, profile_name) = {
        let mut last = control.last_applied.lock().await;
        // Read under the lock: a later profile switch can't be overtaken by an earlier one.
        let (profile_id, profile_name) = active_profile().await;
        let now = desired(&deck.settings_store().get(), &profile_id, demo_active());
        let server_ok = deck.running().ok;
        if needs_apply(&last, &now, server_ok) {
            if last.as_ref() != Some(&now) {
                apply_telemetry(app, &now);
            }
            if now.0 != server_ok {
                if !now.0 {
                    deck.hub().cancel_pairing();
                }
                let state = apply_and_emit(app, &deck, now.0).await;
                log::info!("cockpit: server {} (ok = {})", if now.0 { "started" } else { "stopped" }, state.ok);
            }
            *last = Some(now);
        }
        (profile_id, profile_name)
    };
    let state = build_state(app, profile_id, profile_name).await;
    if let Err(e) = app.emit(EVENT_COCKPIT_STATE, &state) {
        log::warn!("cockpit: cannot emit {EVENT_COCKPIT_STATE}: {e}");
    }
    Ok(state)
}

/// Starts or stops the real telemetry client (never in demo mode).
fn apply_telemetry(app: &AppHandle, now: &Applied) {
    if demo_active() {
        log::warn!("cockpit: demo mode, not touching the mock telemetry (on = {})", now.0);
        return;
    }
    let manager = app.state::<TelemetryManager>();
    match now {
        (true, Some(passphrase)) => manager.start(app.clone(), passphrase),
        (true, None) => {
            log::warn!("cockpit: switch on but no passphrase stored; telemetry not started");
            manager.stop();
        }
        (false, _) => manager.stop(),
    }
}

/// Restarts the LAN server after a network change when the active profile's
/// switch is on (`force`: also when it runs), and stops one left running while
/// off. Takes the apply lock, so it never races [`apply_effective`].
pub(crate) async fn restart_server_if_on(app: &AppHandle, force: bool) {
    let control = app.state::<CockpitControl>();
    let deck = app.state::<DeckManager>();
    let _apply = control.last_applied.lock().await;
    let (profile_id, _) = active_profile().await;
    let on = profile_switch::effective(&deck.settings_store().get(), &profile_id, demo_active());
    let ok = deck.running().ok;
    if (on && (force || !ok)) || (!on && ok) {
        apply_and_emit(app, &deck, on).await;
    }
}

/// App start: one-time migration from `config.json`, drops switches of
/// deleted profiles, then applies the active profile's switch.
pub async fn startup(app: AppHandle) {
    match config::load_config().await {
        Ok(Some(cfg)) if !cfg.active_launch_profile_id.is_empty() => {
            let legacy = Legacy {
                telemetry_enabled: cfg.telemetry_enabled,
                passphrase: cfg.telemetry_passphrase.clone(),
            };
            let ids: Vec<String> = cfg.launch_profiles.iter().map(|p| p.id.clone()).collect();
            let edit = |s: &mut DeckSettings| {
                let migrated = profile_switch::migrate(s, &legacy, &cfg.active_launch_profile_id);
                let pruned = profile_switch::prune(s, &ids);
                migrated | pruned
            };
            let deck = app.state::<DeckManager>();
            let store = deck.settings_store();
            if edit(&mut store.get()) {
                if let Err(e) = store.update(edit) {
                    log::error!("cockpit: migrated deck settings not saved: {e}");
                }
            }
        }
        // No config yet, or unreadable: never migrate or prune on a guess.
        Ok(_) => {}
        Err(e) => log::warn!("cockpit: config not loaded, skipping migration: {e}"),
    }
    match apply_effective(&app).await {
        Ok(state) => log::info!("cockpit: startup, switch on = {}", state.enabled),
        Err(e) => log::error!("cockpit: startup apply failed: {e}"),
    }
}

/// Profile hook: applies the newly active profile. Errors are logged only.
pub async fn after_profile_switch(app: &AppHandle) {
    if let Err(e) = apply_effective(app).await {
        log::warn!("cockpit: apply after profile change failed: {e}");
    }
}

/// Profile hook: forgets switches of deleted profiles, then applies.
pub async fn after_profile_delete(app: &AppHandle, existing_ids: &[String]) {
    let deck = app.state::<DeckManager>();
    let store = deck.settings_store();
    if profile_switch::prune(&mut store.get(), existing_ids) {
        if let Err(e) = store.update(|s| profile_switch::prune(s, existing_ids)) {
            log::warn!("cockpit: pruned deck settings not saved: {e}");
        }
    }
    after_profile_switch(app).await;
}

/// Profile hook: a duplicate starts with the source's switch.
pub fn after_profile_duplicate(app: &AppHandle, from: &str, to: &str) {
    let deck = app.state::<DeckManager>();
    let store = deck.settings_store();
    if let Err(e) = store.update(|s| profile_switch::copy_profile(s, from, to)) {
        log::warn!("cockpit: switch of duplicated profile not saved: {e}");
    }
}

// ---------------------------------------------------------------------------
// Commands

#[tauri::command]
pub async fn cockpit_get_state(app: AppHandle) -> Result<CockpitState, String> {
    cockpit_state(&app).await
}

/// The Starten switch: saves immediately for the active profile, then applies.
#[tauri::command]
pub async fn cockpit_set_profile_enabled(app: AppHandle, enabled: bool) -> Result<CockpitState, String> {
    let (profile_id, _) = active_profile().await;
    require_profile(&profile_id).map_err(|c| code(c, "switch set without an active launch profile"))?;
    let deck = app.state::<DeckManager>();
    if !demo_active() {
        enable_allowed(&deck.settings_store().get(), enabled).map_err(|c| code(c, "switch on before setup"))?;
    }
    if game_running().await {
        app.state::<CockpitControl>().pending_restart.store(true, Ordering::Relaxed);
    }
    deck.settings_store()
        .update(|s| {
            s.profiles.insert(profile_id.clone(), enabled);
        })
        .map_err(|e| code("settings_save_failed", e))?;
    log::info!("cockpit: switch = {enabled} for profile {profile_id}");
    apply_effective(&app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(pass: &str) -> Applied {
        (true, Some(pass.to_string()))
    }

    const OFF: Applied = (false, None);

    #[test]
    fn same_state_running_server_is_noop() {
        assert!(!needs_apply(&Some(on("p")), &on("p"), true));
        assert!(!needs_apply(&Some(OFF), &OFF, false));
    }

    #[test]
    fn passphrase_change_reapplies() {
        assert!(needs_apply(&Some(on("old")), &on("new"), true));
    }

    #[test]
    fn off_to_on_applies() {
        assert!(needs_apply(&Some(OFF), &on("p"), false));
        assert!(needs_apply(&Some(on("p")), &OFF, true));
        // nothing applied yet (app start)
        assert!(needs_apply(&None, &OFF, false));
    }

    #[test]
    fn server_down_while_on_reapplies() {
        assert!(needs_apply(&Some(on("p")), &on("p"), false));
        // and a server left running while off is stopped
        assert!(needs_apply(&Some(OFF), &OFF, true));
    }

    fn settings(on: Option<bool>, pass: Option<&str>, setup_done: bool) -> DeckSettings {
        let mut s = DeckSettings {
            passphrase: pass.map(str::to_string),
            setup_done,
            actions_enabled: true,
            ..DeckSettings::default()
        };
        if let Some(v) = on {
            s.profiles.insert("p1".into(), v);
        }
        s
    }

    #[test]
    fn launch_writes_on_with_passphrase() {
        let s = settings(Some(true), Some("secret"), true);
        assert!(matches!(
            launch_action(&s, "p1", false),
            Some(GameTelemetry::On { passphrase: "secret", actions: true })
        ));
        // another profile is off: Off after setup
        assert!(matches!(launch_action(&s, "p2", false), Some(GameTelemetry::Off)));
    }

    #[test]
    fn launch_writes_off_only_after_setup() {
        let s = settings(Some(false), Some("secret"), true);
        assert!(matches!(launch_action(&s, "p1", false), Some(GameTelemetry::Off)));
        // never set up: the game files are left alone
        let s = settings(Some(false), None, false);
        assert!(launch_action(&s, "p1", false).is_none());
        let s = settings(None, None, false);
        assert!(launch_action(&s, "p1", false).is_none());
    }

    #[test]
    fn launch_leaves_files_alone_when_on_but_not_set_up() {
        // migrated by an earlier build: switch on, setup never done
        let s = settings(Some(true), None, false);
        assert!(launch_action(&s, "p1", false).is_none());
    }

    #[test]
    fn switch_needs_an_active_profile() {
        assert_eq!(require_profile(""), Err("no_profile"));
        assert_eq!(require_profile("p1"), Ok(()));
    }

    #[test]
    fn launch_skips_on_without_passphrase() {
        let s = settings(Some(true), None, true);
        assert!(launch_action(&s, "p1", false).is_none());
    }

    #[test]
    fn enable_before_setup_is_refused() {
        let fresh = settings(None, None, false);
        assert_eq!(enable_allowed(&fresh, true), Err("setup_required"));
        assert_eq!(enable_allowed(&fresh, false), Ok(()));
        let done = settings(None, Some("p"), true);
        assert_eq!(enable_allowed(&done, true), Ok(()));
        assert_eq!(enable_allowed(&done, false), Ok(()));
    }

    fn write(channel: &str, user_cfg: Result<(), String>, attributes: Result<MergeOutcome, String>) -> ChannelWrite {
        ChannelWrite { channel: channel.into(), user_cfg, attributes }
    }

    #[test]
    fn launch_note_shows_every_channel_and_attributes_errors() {
        let lines = launch_note_lines(
            true,
            &[
                write("LIVE", Ok(()), Ok(MergeOutcome::Written)),
                write("PTU", Ok(()), Err("unparsable".into())),
                write("EPTU", Err("write failed".into()), Ok(MergeOutcome::Missing)),
            ],
        );
        assert_eq!(lines.len(), 4);
        assert!(lines[0].contains("on"));
        assert!(lines[1].contains("LIVE: USER.cfg ok, attributes.xml updated"), "{}", lines[1]);
        assert!(lines[2].contains("PTU: USER.cfg ok, attributes.xml skipped (unparsable)"), "{}", lines[2]);
        assert!(lines[3].contains("EPTU: USER.cfg skipped (write failed), attributes.xml skipped (not present)"));
        assert_eq!(launch_note_lines(false, &[]), vec!["Telemetry:  skipped (no game channel folder found)"]);
    }
}
