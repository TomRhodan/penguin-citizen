//! Tauri commands for the telemetry settings section (display only).

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use super::{CockpitSnapshot, TelemetryManager, TelemetryStatus};
use crate::config::{self, AppConfig};

/// What the settings page needs to render the telemetry section.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TelemetryState {
    pub enabled: bool,
    pub status: TelemetryStatus,
    pub snapshot: Option<CockpitSnapshot>,
}

/// Pure part of enabling/disabling: flips the flag and makes sure a passphrase
/// exists once enabled. Disabling keeps the passphrase so re-enabling reuses it.
fn apply_enabled(cfg: &mut AppConfig, enabled: bool) {
    cfg.telemetry_enabled = enabled;
    if enabled {
        config::ensure_passphrase(cfg);
    }
}

fn state_of(manager: &TelemetryManager, enabled: bool) -> TelemetryState {
    let (status, snapshot) = manager.current();
    TelemetryState { enabled, status, snapshot }
}

#[tauri::command]
pub async fn telemetry_get_state(
    manager: State<'_, TelemetryManager>,
) -> Result<TelemetryState, String> {
    let enabled = config::load_config()
        .await
        .map_err(|e| e.to_string())?
        .map(|c| c.telemetry_enabled)
        .unwrap_or(false);
    Ok(state_of(&manager, enabled))
}

/// Demo mode (feature `deck-demo` + `PENGUIN_DECK_DEMO=1`): the mock game feeds the
/// telemetry manager, so enabling/disabling must not replace it with the real client.
pub(crate) fn demo_active() -> bool {
    #[cfg(feature = "deck-demo")]
    {
        crate::deck::demo::enabled()
    }
    #[cfg(not(feature = "deck-demo"))]
    {
        false
    }
}

/// Persists the flag and starts/stops the client. `only_if_off`: when enabling and
/// telemetry already was on, the running client is left alone (no reconnect).
async fn set_enabled(app: &AppHandle, enabled: bool, only_if_off: bool) -> Result<(), String> {
    let mut cfg = config::load_config()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Configuration not found".to_string())?;
    let was_on = cfg.telemetry_enabled && cfg.telemetry_passphrase.is_some();
    if enabled && only_if_off && was_on {
        return Ok(());
    }
    apply_enabled(&mut cfg, enabled);
    let passphrase = cfg.telemetry_passphrase.clone();
    config::save_config(cfg).await.map_err(|e| e.to_string())?;

    if demo_active() {
        log::warn!("telemetry: demo mode, not touching the mock connection (enabled = {enabled})");
        return Ok(());
    }
    let manager = app.state::<TelemetryManager>();
    if enabled {
        let passphrase = passphrase.ok_or_else(|| "Passphrase missing".to_string())?;
        manager.start(app.clone(), &passphrase);
    } else {
        manager.stop();
    }
    Ok(())
}

/// Turns telemetry on through the normal path unless it already is (Remote Deck).
pub(crate) async fn ensure_enabled(app: &AppHandle) -> Result<(), String> {
    set_enabled(app, true, true).await
}

#[tauri::command]
pub async fn telemetry_set_enabled(app: AppHandle, enabled: bool) -> Result<TelemetryState, String> {
    set_enabled(&app, enabled, false).await?;
    Ok(state_of(&app.state::<TelemetryManager>(), enabled))
}

/// Label of the Cockpit window (matches `capabilities/cockpit.json`).
const COCKPIT_LABEL: &str = "cockpit";

/// Opens the Cockpit window, or focuses it if it already exists.
#[tauri::command]
pub async fn open_cockpit_window(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(COCKPIT_LABEL) {
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    let window = tauri::WebviewWindowBuilder::new(
        &app,
        COCKPIT_LABEL,
        tauri::WebviewUrl::App("cockpit.html".into()),
    )
    .title("Penguin Citizen – Cockpit")
    .inner_size(420.0, 320.0)
    .decorations(true)
    .build()
    .map_err(|e| e.to_string())?;
    crate::restore_window_state(&window);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_enabled_generates_passphrase_once() {
        let mut cfg = AppConfig::default();
        assert!(cfg.telemetry_passphrase.is_none());

        apply_enabled(&mut cfg, true);
        assert!(cfg.telemetry_enabled);
        let first = cfg.telemetry_passphrase.clone().expect("passphrase");
        assert_eq!(first.len(), 32);

        apply_enabled(&mut cfg, false);
        assert!(!cfg.telemetry_enabled);
        assert_eq!(cfg.telemetry_passphrase.as_deref(), Some(first.as_str()));

        apply_enabled(&mut cfg, true);
        assert_eq!(cfg.telemetry_passphrase.as_deref(), Some(first.as_str()));
    }

    #[test]
    fn disabling_fresh_config_creates_no_passphrase() {
        let mut cfg = AppConfig::default();
        apply_enabled(&mut cfg, false);
        assert!(cfg.telemetry_passphrase.is_none());
    }
}
