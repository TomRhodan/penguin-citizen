//! Demo mode (feature `deck-demo`): replaces the real game connection with
//! RSI's mock telemetry server playing a scripted scenario ([`demo_frames`]:
//! on foot, flying, combat, quantum, crew seat, mining, salvage, scanning,
//! dead). It loops: after the last frame the stream ends and the client
//! reconnects and replays, with a brief reconnect flicker. So the deck can be
//! developed and shown without Star Citizen running. Enabled by
//! `PENGUIN_DECK_DEMO=1`.
//!
//! [`demo_frames`]: super::demo_frames

use std::time::Duration;

use sc_telemetry_mock::{AfterFrames, ListActions, MockServer};
use sc_telemetry_proto::v1::TriggerableAction;
use tauri::{AppHandle, Manager};

use crate::deck::demo_frames::demo_frames;
use crate::deck::layout::{action_names, default_layout, held_action_names};
use crate::telemetry::TelemetryManager;

/// Env var that switches demo mode on.
pub const ENV: &str = "PENGUIN_DECK_DEMO";
/// Fixed passphrase shared by the mock and the client.
pub const PASSPHRASE: &str = "penguin-deck-demo";
/// Gap between demo frames (the scenario's phase lengths assume 100 ms).
const FRAME_INTERVAL: Duration = Duration::from_millis(100);

/// Whether demo mode is requested.
pub fn enabled() -> bool {
    std::env::var(ENV).is_ok_and(|v| v == "1")
}

/// Actions the demo game offers: every action the default layout can fire
/// (all answer `Ok`), holdable where the layout sends a hold, so the demo
/// deck has no disabled blocks.
fn demo_actions() -> Vec<TriggerableAction> {
    let layout = default_layout();
    let held = held_action_names(&layout);
    action_names(&layout)
        .into_iter()
        .map(|name| TriggerableAction {
            action_name: name.to_owned(),
            category: "demo".to_owned(),
            holdable: held.contains(&name),
        })
        .collect()
}

/// Keeps the mock alive for the whole app run.
struct DemoServer {
    _mock: MockServer,
}

/// Starts the mock and points the telemetry manager at it. Replaces the
/// normal telemetry start; call only when [`enabled`].
pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mock = MockServer::builder()
            .frames(demo_frames(chrono::Utc::now().timestamp_millis()))
            .interval(FRAME_INTERVAL)
            .after_frames(AfterFrames::EndStream)
            .passphrase(PASSPHRASE)
            .list_actions(ListActions::Ok(demo_actions()))
            .start()
            .await;
        let addr = mock.addr().to_string();
        log::warn!("DEMO MODE: mock game telemetry on {addr}; no real game connection");
        app.manage(DemoServer { _mock: mock });
        app.state::<TelemetryManager>()
            .start_with_endpoint(app.clone(), &addr, PASSPHRASE);
    });
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sc_telemetry_client::stream::{channels, ConnectionStatus};
    use tokio::sync::watch;
    use tokio::time::timeout;

    use super::*;
    use crate::deck::demo_frames::{Phase, SCRIPT};
    use crate::deck::session::{DeckHub, Transport};
    use crate::deck::settings::DeckSettingsStore;

    /// Writes what the deck receives in the middle of the demo's combat to the
    /// file named in `PENGUIN_DECK_DUMP`. `npm run screenshots` runs this to
    /// show the real page with real messages, without the app or the game.
    #[tokio::test(start_paused = true)]
    #[ignore = "writes a file for scripts/screenshots.mjs"]
    async fn dump_messages_for_screenshots() {
        let path = std::env::var("PENGUIN_DECK_DUMP").expect("PENGUIN_DECK_DUMP names the output file");
        let before: usize = SCRIPT.iter().take_while(|(phase, _)| *phase != Phase::PilotCombat).map(|(_, len)| len).sum();
        let frames = demo_frames(chrono::Utc::now().timestamp_millis());
        let (senders, receivers) = channels();
        for frame in &frames[..=before + 85] {
            senders.contract.send_if_modified(|c| c.absorb(frame));
        }
        senders.frames.send_replace(Some(frames[before + 85].clone()));
        senders.actions.send_replace(Some(Arc::from(demo_actions())));
        senders.status.send_replace(ConnectionStatus::Connected);

        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(DeckSettingsStore::open(dir.path().join("deck.json")));
        store.update(|s| s.actions_enabled = true).unwrap();
        let (_session, session) = watch::channel(Some(receivers));
        let mut client = DeckHub::new(session, store, default_layout()).connect(Transport::Local);
        let mut messages = Vec::new();
        while let Ok(Some(msg)) = timeout(Duration::from_secs(1), client.from_session.recv()).await {
            messages.push(msg);
        }
        std::fs::write(path, serde_json::to_string(&messages).unwrap()).unwrap();
    }
}
