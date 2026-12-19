//! Tauri commands for the telemetry settings section, the Cockpit window, and
//! the Cockpit window's bridge to the Remote Deck.
//!
//! The Cockpit window shows the deck UI (`cockpit.html`). Instead of the
//! WebSocket it talks to the deck hub through [`CockpitBridge`]:
//! `deck_local_connect` starts a pre-authenticated `Transport::Local` session,
//! `deck_local_send` passes one client message, and every server message is
//! emitted to the window as the `deck-local` event (same JSON as on the socket).

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tokio::task::JoinHandle;

use super::{TelemetryManager, TelemetryStatus};
use crate::config::{self, AppConfig};
use crate::deck::commands::DeckManager;
use crate::deck::protocol::{ClientMsg, ServerMsg};
use crate::deck::session::{DeckHub, SessionHandle, Transport};

/// What the settings page needs to render the telemetry section.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TelemetryState {
    pub enabled: bool,
    pub status: TelemetryStatus,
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
    TelemetryState {
        enabled,
        status: manager.status(),
    }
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
    // A 6x4 deck of 64 px+ blocks plus the header.
    .inner_size(960.0, 600.0)
    .min_inner_size(560.0, 400.0)
    .decorations(true)
    .build()
    .map_err(|e| e.to_string())?;
    crate::restore_window_state(&window);
    let handle = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            handle.state::<CockpitBridge>().disconnect();
        }
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// Cockpit ↔ deck bridge
// ---------------------------------------------------------------------------

/// Event that carries every `ServerMsg` to the Cockpit window.
pub const EVENT_DECK_LOCAL: &str = "deck-local";

/// The live local session: the way in, and the task forwarding the way out.
struct LocalSession {
    to_session: tokio::sync::mpsc::Sender<ClientMsg>,
    forward: JoinHandle<()>,
}

impl Drop for LocalSession {
    fn drop(&mut self) {
        // Dropping `to_session` (with this struct) ends the hub session.
        self.forward.abort();
    }
}

/// The Cockpit window's deck session (at most one; a reload replaces it).
#[derive(Default)]
pub struct CockpitBridge {
    session: Mutex<Option<LocalSession>>,
}

impl CockpitBridge {
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<LocalSession>> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts a fresh pre-authenticated session whose messages go to `sink`,
    /// ending the previous one. The session ends when `sink` returns `false`.
    /// Must run inside a tokio runtime.
    pub fn connect(&self, hub: &DeckHub, sink: impl Fn(&ServerMsg) -> bool + Send + 'static) {
        let SessionHandle {
            to_session,
            mut from_session,
        } = hub.connect(Transport::Local);
        let forward = tokio::spawn(async move {
            while let Some(msg) = from_session.recv().await {
                if !sink(&msg) {
                    break;
                }
            }
        });
        let old = self.slot().replace(LocalSession { to_session, forward });
        drop(old);
    }

    /// Passes one client message to the session.
    pub async fn send(&self, msg: ClientMsg) -> Result<(), String> {
        let tx = self
            .slot()
            .as_ref()
            .map(|s| s.to_session.clone())
            .ok_or_else(|| "not_connected".to_string())?;
        tx.send(msg).await.map_err(|_| "session_ended".to_string())
    }

    /// Ends the session (the window closed).
    pub fn disconnect(&self) {
        let old = self.slot().take();
        drop(old);
    }
}

/// Starts (or restarts) the calling window's deck session. Its messages arrive
/// as `deck-local` events; listen before calling this.
#[tauri::command]
pub async fn deck_local_connect(
    window: WebviewWindow,
    bridge: State<'_, CockpitBridge>,
    deck: State<'_, DeckManager>,
) -> Result<(), String> {
    let app = window.app_handle().clone();
    let label = window.label().to_owned();
    bridge.connect(deck.hub(), move |msg| {
        if app.get_webview_window(&label).is_none() {
            return false;
        }
        if let Err(e) = app.emit_to(label.as_str(), EVENT_DECK_LOCAL, msg) {
            log::warn!("deck: cockpit emit failed: {e}");
        }
        true
    });
    log::info!("deck: cockpit window connected");
    Ok(())
}

/// One client message from the Cockpit window (`press`, `page`).
#[tauri::command]
pub async fn deck_local_send(bridge: State<'_, CockpitBridge>, msg: ClientMsg) -> Result<(), String> {
    bridge.send(msg).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use sc_telemetry_client::stream::channels;
    use tokio::sync::{mpsc, watch};

    use crate::deck::layout::default_layout;
    use crate::deck::settings::DeckSettingsStore;

    #[tokio::test]
    async fn local_session_needs_no_auth_and_gets_hello() {
        let dir = tempfile::tempdir().unwrap();
        let (senders, receivers) = channels();
        let (_session_tx, session_rx) = watch::channel(Some(receivers));
        let store = Arc::new(DeckSettingsStore::open(dir.path().join("deck.json")));
        let hub = DeckHub::new(session_rx, store, default_layout());
        let bridge = CockpitBridge::default();
        let wait = std::time::Duration::from_secs(2);

        let (tx, mut rx) = mpsc::unbounded_channel();
        bridge.connect(&hub, move |msg| tx.send(msg.clone()).is_ok());
        // No auth sent: the first message is the hello.
        let first = tokio::time::timeout(wait, rx.recv()).await.unwrap().unwrap();
        assert!(matches!(first, ServerMsg::Hello { protocol: 1, .. }), "{first:?}");

        // Presses go through without auth; actions are off by default, so the
        // result is `actions_disabled` and the game is never asked.
        bridge
            .send(ClientMsg::Press {
                press_id: "p1".into(),
                action: "v_lights".into(),
                hold_ms: None,
            })
            .await
            .unwrap();
        let result = loop {
            let msg = tokio::time::timeout(wait, rx.recv()).await.unwrap().unwrap();
            if let ServerMsg::ActionResult { press_id, status } = msg {
                break (press_id, status);
            }
        };
        assert_eq!(
            result,
            ("p1".to_string(), crate::deck::actions::PressStatus::ActionsDisabled)
        );

        // A reconnect (window reload) replaces the session: a fresh hello, and
        // the old session's channel is closed.
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        bridge.connect(&hub, move |msg| tx2.send(msg.clone()).is_ok());
        let first = tokio::time::timeout(wait, rx2.recv()).await.unwrap().unwrap();
        assert!(matches!(first, ServerMsg::Hello { .. }), "{first:?}");
        tokio::time::timeout(wait, async { while rx.recv().await.is_some() {} })
            .await
            .expect("old session's forwarder ended");

        bridge.disconnect();
        assert_eq!(
            bridge.send(ClientMsg::Page { name: "SHIP".into() }).await,
            Err("not_connected".to_string())
        );
        drop(senders);
    }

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
