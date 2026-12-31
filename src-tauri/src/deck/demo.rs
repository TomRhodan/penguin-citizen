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
