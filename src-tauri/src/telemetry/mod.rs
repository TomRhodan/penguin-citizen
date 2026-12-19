//! SC Game Telemetry prototype (display only).
//!
//! [`TelemetryManager`] runs RSI's `sc-telemetry-client` game task against the
//! local game endpoint and forwards a throttled, display-only view of it as
//! Tauri events:
//! - `telemetry-status` ([`TelemetryStatus`]) — immediately, only when the
//!   mapped status changes,
//! - `telemetry-frame` ([`CockpitSnapshot`]) — at most every 200 ms and only
//!   when the snapshot differs from the last one sent.
//!
//! Display only: nothing here triggers game actions.

pub mod snapshot;
pub mod user_cfg;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use sc_telemetry_client::stream::{self, ConnectionStatus, Dial, GameTask};
use sc_telemetry_client::Passphrase;
use sc_telemetry_proto::v1::TelemetryStreamResponse;
use tauri::{AppHandle, Emitter};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;

pub use snapshot::{map_status, snapshot_from_frame, CockpitSnapshot, TelemetryStatus};

/// The game's telemetry endpoint (fixed by the game).
pub const ENDPOINT: &str = "127.0.0.1:2942";
/// Minimum gap between two `telemetry-frame` events (≤ 5 Hz).
pub const FRAME_INTERVAL: Duration = Duration::from_millis(200);

pub const EVENT_STATUS: &str = "telemetry-status";
pub const EVENT_FRAME: &str = "telemetry-frame";

/// What the forwarder hands to the UI.
#[derive(Clone, Debug, PartialEq)]
pub enum TelemetryEvent {
    Status(TelemetryStatus),
    Frame(CockpitSnapshot),
}

type Sink = Arc<dyn Fn(TelemetryEvent) + Send + Sync>;

/// Rate limiter + dedupe for frame events, with a trailing flush so the last
/// value of a burst is not lost.
#[derive(Default)]
struct FrameGate {
    last_emit: Option<Instant>,
    last_sent: Option<CockpitSnapshot>,
    pending: Option<CockpitSnapshot>,
}

impl FrameGate {
    /// Offers a new snapshot; returns it if it should be emitted now.
    fn offer(&mut self, snap: CockpitSnapshot, now: Instant) -> Option<CockpitSnapshot> {
        if self.last_sent.as_ref() == Some(&snap) {
            self.pending = None;
            return None;
        }
        self.pending = Some(snap);
        self.flush(now)
    }

    /// When a held-back snapshot becomes due, if any.
    fn deadline(&self) -> Option<Instant> {
        self.pending.as_ref()?;
        Some(self.last_emit.map_or_else(Instant::now, |t| t + FRAME_INTERVAL))
    }

    /// Emits the held-back snapshot once it is due.
    fn flush(&mut self, now: Instant) -> Option<CockpitSnapshot> {
        self.pending.as_ref()?;
        if self.last_emit.is_some_and(|t| now < t + FRAME_INTERVAL) {
            return None;
        }
        let snap = self.pending.take()?;
        self.last_emit = Some(now);
        self.last_sent = Some(snap.clone());
        Some(snap)
    }

    /// The session ended: forget what was sent so the next session's first
    /// frame goes out even if it equals the old one.
    fn reset(&mut self) {
        self.last_sent = None;
        self.pending = None;
    }
}

/// Last values (for a window that opens after events were sent), tagged with
/// the generation of the run allowed to change them.
struct Last {
    generation: u64,
    status: TelemetryStatus,
    snapshot: Option<CockpitSnapshot>,
}

impl Default for Last {
    fn default() -> Self {
        Self {
            generation: 0,
            status: TelemetryStatus::Off,
            snapshot: None,
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A forwarder's handle on `Last` + sink. Every write/emit happens under the
/// `Last` lock and only while `generation` is still current, so a forwarder
/// that was aborted (abort is asynchronous) can't leak a stale value or
/// event after `stop()` / a restart.
struct Publisher {
    last: Arc<Mutex<Last>>,
    generation: u64,
    sink: Sink,
}

impl Publisher {
    /// Runs `f` on `Last` and emits what it returns. Returns `false` if this
    /// run has been superseded (nothing written, nothing emitted).
    fn publish(&self, f: impl FnOnce(&mut Last) -> Option<TelemetryEvent>) -> bool {
        let mut last = lock(&self.last);
        if last.generation != self.generation {
            return false;
        }
        if let Some(ev) = f(&mut last) {
            (self.sink)(ev);
        }
        true
    }
}

struct Running {
    game: GameTask,
    forwarder: JoinHandle<()>,
}

impl Running {
    fn abort(self) {
        self.forwarder.abort();
        self.game.abort();
    }
}

#[derive(Default)]
struct Control {
    run: Option<Running>,
    sink: Option<Sink>,
}

/// Owns the telemetry client task; held in Tauri state.
///
/// Lock order: `control` before `last`. `control` is held across
/// abort-old → spawn → store, so concurrent `start`/`stop` calls can't leak
/// a client (dropping a `GameTask` does not stop it).
#[derive(Default)]
pub struct TelemetryManager {
    control: Mutex<Control>,
    last: Arc<Mutex<Last>>,
}

impl TelemetryManager {
    /// Starts (or restarts) the client against the game endpoint and emits
    /// events through `app`.
    pub fn start(&self, app: AppHandle, passphrase: &str) {
        let sink: Sink = Arc::new(move |ev| {
            let res = match ev {
                TelemetryEvent::Status(s) => app.emit(EVENT_STATUS, s),
                TelemetryEvent::Frame(f) => app.emit(EVENT_FRAME, f),
            };
            if let Err(e) = res {
                log::warn!("telemetry: emit failed: {e}");
            }
        });
        self.start_with(ENDPOINT, passphrase, sink);
    }

    fn start_with(&self, addr: &str, passphrase: &str, sink: Sink) {
        let mut control = lock(&self.control);
        if let Some(old) = control.run.take() {
            old.abort();
        }
        control.sink = Some(sink.clone());

        // New generation: the old run can no longer write; the previous
        // session's snapshot is gone.
        let generation = {
            let mut last = lock(&self.last);
            last.generation = last.generation.wrapping_add(1);
            last.status = TelemetryStatus::Waiting;
            last.snapshot = None;
            last.generation
        };
        let publisher = Publisher {
            last: self.last.clone(),
            generation,
            sink,
        };

        let passphrase = match Passphrase::parse(passphrase) {
            Ok(p) => p,
            Err(e) => {
                log::error!("telemetry: invalid passphrase: {e}");
                publisher.publish(|last| {
                    last.status = TelemetryStatus::WrongPassphrase;
                    Some(TelemetryEvent::Status(TelemetryStatus::WrongPassphrase))
                });
                return;
            }
        };

        // The RSI client spawns onto the *current* tokio runtime; Tauri's
        // setup hook isn't inside one, so enter Tauri's runtime if needed.
        let rt = tokio::runtime::Handle::try_current()
            .unwrap_or_else(|_| tauri::async_runtime::handle().inner().clone());
        let _guard = rt.enter();

        let (senders, receivers) = stream::channels();
        let game = stream::spawn(
            Dial {
                addr: addr.to_string(),
                passphrase,
                after_rejection: false,
                fast_until: None,
            },
            senders,
        );
        let forwarder = tokio::spawn(forward(receivers.frames, receivers.status, publisher));
        log::info!("telemetry: client started for {addr}");
        control.run = Some(Running { game, forwarder });
    }

    /// Stops the client and reports `Off`.
    #[allow(dead_code)] // consumed by the telemetry commands in Task 4
    pub fn stop(&self) {
        let mut control = lock(&self.control);
        if let Some(old) = control.run.take() {
            old.abort();
            log::info!("telemetry: client stopped");
        }
        let Some(sink) = control.sink.take() else {
            return;
        };
        let mut last = lock(&self.last);
        last.generation = last.generation.wrapping_add(1);
        last.status = TelemetryStatus::Off;
        last.snapshot = None;
        // Emitted under the lock: no superseded forwarder can slip in after.
        sink(TelemetryEvent::Status(TelemetryStatus::Off));
    }

    /// Last known status and snapshot.
    #[allow(dead_code)] // consumed by the telemetry commands in Task 4
    pub fn current(&self) -> (TelemetryStatus, Option<CockpitSnapshot>) {
        let last = lock(&self.last);
        (last.status, last.snapshot.clone())
    }
}

/// Bridges the client's watch channels to the UI: status immediately on
/// change, frames through the [`FrameGate`]. Runs until aborted, superseded
/// (generation changed) or the client task ends.
async fn forward(
    mut frames: watch::Receiver<Option<TelemetryStreamResponse>>,
    mut status: watch::Receiver<ConnectionStatus>,
    publisher: Publisher,
) {
    let mut sent_status: Option<TelemetryStatus> = None;
    let mut gate = FrameGate::default();

    // Only log/emit when the *mapped* status changes: the client cycles
    // Connecting/Disconnected on every retry while the game isn't running.
    let mut on_status = |raw: &ConnectionStatus| -> bool {
        let mapped = map_status(raw);
        if sent_status == Some(mapped) {
            return true;
        }
        sent_status = Some(mapped);
        publisher.publish(|last| {
            log::info!("telemetry: status {mapped:?} ({raw:?})");
            last.status = mapped;
            Some(TelemetryEvent::Status(mapped))
        })
    };
    if !on_status(&status.borrow_and_update()) {
        return;
    }

    loop {
        let deadline = gate.deadline();
        tokio::select! {
            changed = status.changed() => {
                // Either way the newest value is readable; a closed channel
                // means the client task ended (e.g. after Unauthenticated).
                let current = on_status(&status.borrow_and_update());
                if changed.is_err() || !current {
                    break;
                }
            }
            changed = frames.changed() => {
                if changed.is_err() {
                    on_status(&status.borrow_and_update());
                    break;
                }
                let snap = frames.borrow_and_update().as_ref().map(snapshot_from_frame);
                let now = Instant::now();
                let current = publisher.publish(|last| {
                    last.snapshot = snap.clone();
                    match snap {
                        // No session: drop stale values, start fresh next session.
                        None => {
                            gate.reset();
                            None
                        }
                        Some(snap) => gate.offer(snap, now).map(TelemetryEvent::Frame),
                    }
                });
                if !current {
                    break;
                }
            }
            _ = sleep_until_opt(deadline), if deadline.is_some() => {
                let current = publisher
                    .publish(|_| gate.flush(Instant::now()).map(TelemetryEvent::Frame));
                if !current {
                    break;
                }
            }
        }
    }
}

async fn sleep_until_opt(deadline: Option<Instant>) {
    if let Some(d) = deadline {
        tokio::time::sleep_until(d).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_telemetry_mock::{sample_frames, MockServer};
    use sc_telemetry_proto::v1::{ActorFrame, ActorVitals, Gauge};
    use tokio::sync::mpsc;

    fn snap(health: f32) -> CockpitSnapshot {
        CockpitSnapshot {
            health: Some(health),
            ..Default::default()
        }
    }

    // ── FrameGate ──

    #[test]
    fn gate_emits_first_frame_immediately() {
        let mut g = FrameGate::default();
        let t0 = Instant::now();
        assert_eq!(g.offer(snap(0.1), t0), Some(snap(0.1)));
        assert_eq!(g.deadline(), None);
    }

    #[test]
    fn gate_holds_back_frames_within_interval_and_flushes_latest() {
        let mut g = FrameGate::default();
        let t0 = Instant::now();
        g.offer(snap(0.1), t0);
        assert_eq!(g.offer(snap(0.2), t0 + Duration::from_millis(50)), None);
        assert_eq!(g.offer(snap(0.3), t0 + Duration::from_millis(100)), None);
        assert_eq!(g.deadline(), Some(t0 + FRAME_INTERVAL));
        assert_eq!(g.flush(t0 + Duration::from_millis(150)), None, "not due");
        assert_eq!(g.flush(t0 + FRAME_INTERVAL), Some(snap(0.3)));
        assert_eq!(g.deadline(), None);
    }

    #[test]
    fn gate_emits_after_interval() {
        let mut g = FrameGate::default();
        let t0 = Instant::now();
        g.offer(snap(0.1), t0);
        assert_eq!(g.offer(snap(0.2), t0 + FRAME_INTERVAL), Some(snap(0.2)));
    }

    #[test]
    fn gate_drops_unchanged_snapshots() {
        let mut g = FrameGate::default();
        let t0 = Instant::now();
        g.offer(snap(0.1), t0);
        assert_eq!(g.offer(snap(0.1), t0 + Duration::from_secs(1)), None);
        // A change held back, then reverted to the sent value: nothing pending.
        let mut g = FrameGate::default();
        g.offer(snap(0.1), t0);
        assert_eq!(g.offer(snap(0.2), t0 + Duration::from_millis(50)), None);
        assert_eq!(g.offer(snap(0.1), t0 + Duration::from_millis(100)), None);
        assert_eq!(g.deadline(), None);
    }

    #[test]
    fn gate_reset_resends_equal_snapshot_but_keeps_rate() {
        let mut g = FrameGate::default();
        let t0 = Instant::now();
        g.offer(snap(0.1), t0);
        g.offer(snap(0.2), t0 + Duration::from_millis(50));
        g.reset();
        assert_eq!(g.deadline(), None, "pending dropped on reset");
        assert_eq!(g.offer(snap(0.1), t0 + Duration::from_millis(60)), None);
        assert_eq!(g.flush(t0 + FRAME_INTERVAL), Some(snap(0.1)));
    }

    // ── forwarder ──

    fn collecting_sink() -> (Sink, mpsc::UnboundedReceiver<(Instant, TelemetryEvent)>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let sink: Sink = Arc::new(move |ev| {
            let _ = tx.send((Instant::now(), ev));
        });
        (sink, rx)
    }

    fn publisher(last: &Arc<Mutex<Last>>, generation: u64, sink: Sink) -> Publisher {
        Publisher {
            last: last.clone(),
            generation,
            sink,
        }
    }

    fn drain(rx: &mut mpsc::UnboundedReceiver<(Instant, TelemetryEvent)>) -> Vec<TelemetryEvent> {
        let mut out = Vec::new();
        while let Ok((_, ev)) = rx.try_recv() {
            out.push(ev);
        }
        out
    }

    #[tokio::test]
    async fn forwarder_emits_status_only_on_mapped_change() {
        let (senders, receivers) = stream::channels();
        let (sink, mut rx) = collecting_sink();
        let last = Arc::new(Mutex::new(Last::default()));
        let task = tokio::spawn(forward(
            receivers.frames,
            receivers.status,
            publisher(&last, 0, sink),
        ));
        let step = || tokio::time::sleep(Duration::from_millis(20));
        step().await;
        // Game not running: the client cycles through these on every retry.
        for _ in 0..3 {
            senders.status.send_replace(ConnectionStatus::Connecting);
            step().await;
            senders.status.send_replace(ConnectionStatus::Disconnected {
                last_error: Some("connection refused".into()),
            });
            step().await;
        }
        senders.status.send_replace(ConnectionStatus::Connected);
        step().await;
        task.abort();
        assert_eq!(
            drain(&mut rx),
            vec![
                TelemetryEvent::Status(TelemetryStatus::Waiting),
                TelemetryEvent::Status(TelemetryStatus::Connected),
            ]
        );
        assert_eq!(last.lock().unwrap().status, TelemetryStatus::Connected);
    }

    #[tokio::test]
    async fn forwarder_clears_snapshot_when_session_ends() {
        let (senders, receivers) = stream::channels();
        let (sink, mut rx) = collecting_sink();
        let last = Arc::new(Mutex::new(Last::default()));
        let task = tokio::spawn(forward(
            receivers.frames,
            receivers.status,
            publisher(&last, 0, sink),
        ));
        senders.frames.send_replace(Some(health_frame(5.0)));
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(last.lock().unwrap().snapshot.is_some());
        senders.frames.send_replace(None);
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(last.lock().unwrap().snapshot.is_none(), "no stale values");
        // Same frame again after reconnect is sent again.
        tokio::time::sleep(FRAME_INTERVAL).await;
        senders.frames.send_replace(Some(health_frame(5.0)));
        tokio::time::sleep(Duration::from_millis(20)).await;
        task.abort();
        let frames = drain(&mut rx)
            .into_iter()
            .filter(|e| matches!(e, TelemetryEvent::Frame(_)))
            .count();
        assert_eq!(frames, 2);
    }

    // ── against RSI's mock server ──

    fn health_frame(current: f32) -> TelemetryStreamResponse {
        TelemetryStreamResponse {
            actor: Some(ActorFrame {
                vitals: Some(ActorVitals {
                    health: Some(Gauge {
                        current,
                        max: 100.0,
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    async fn wait_for(
        rx: &mut mpsc::UnboundedReceiver<(Instant, TelemetryEvent)>,
        timeout: Duration,
        want: impl Fn(&TelemetryEvent) -> bool,
    ) -> bool {
        tokio::time::timeout(timeout, async {
            while let Some((_, ev)) = rx.recv().await {
                if want(&ev) {
                    return;
                }
            }
        })
        .await
        .is_ok()
    }

    #[tokio::test]
    async fn streams_from_mock_and_reports_wrong_passphrase() {
        // Right passphrase: frames flow, status connected.
        let mock = MockServer::builder()
            .frames(sample_frames(20))
            .interval(Duration::from_millis(20))
            .passphrase("test-passphrase")
            .start()
            .await;
        let manager = TelemetryManager::default();
        let (sink, mut rx) = collecting_sink();
        manager.start_with(&mock.addr().to_string(), "test-passphrase", sink);
        assert!(
            wait_for(&mut rx, Duration::from_secs(2), |e| matches!(
                e,
                TelemetryEvent::Frame(_)
            ))
            .await,
            "no frame within 2 s"
        );
        assert_eq!(manager.current().0, TelemetryStatus::Connected);
        assert!(manager.current().1.is_some());

        manager.stop();
        assert_eq!(manager.current(), (TelemetryStatus::Off, None));
        assert!(drain(&mut rx).contains(&TelemetryEvent::Status(TelemetryStatus::Off)));

        // Wrong passphrase: reported as such.
        let (sink, mut rx) = collecting_sink();
        manager.start_with(&mock.addr().to_string(), "wrong", sink);
        assert!(
            wait_for(&mut rx, Duration::from_secs(3), |e| *e
                == TelemetryEvent::Status(TelemetryStatus::WrongPassphrase))
            .await,
            "wrong passphrase not reported within 3 s"
        );
        assert_eq!(manager.current().0, TelemetryStatus::WrongPassphrase);
        manager.stop();
    }

    #[tokio::test]
    async fn mock_frames_are_throttled_to_5hz() {
        let frames: Vec<_> = (0..30).map(|i| health_frame(i as f32)).collect();
        let mock = MockServer::builder()
            .frames(frames)
            .interval(Duration::from_millis(20))
            .start()
            .await;
        let manager = TelemetryManager::default();
        let (sink, mut rx) = collecting_sink();
        manager.start_with(&mock.addr().to_string(), "", sink);
        tokio::time::sleep(Duration::from_millis(1200)).await;
        manager.stop();

        let mut times = Vec::new();
        while let Ok((t, ev)) = rx.try_recv() {
            if matches!(ev, TelemetryEvent::Frame(_)) {
                times.push(t);
            }
        }
        assert!(times.len() >= 2, "expected several frames, got {}", times.len());
        for pair in times.windows(2) {
            // Small slack for timer granularity.
            assert!(
                pair[1] - pair[0] >= FRAME_INTERVAL - Duration::from_millis(5),
                "frames {:?} apart",
                pair[1] - pair[0]
            );
        }
    }

    // ── fix round 1: restart / stop races ──

    async fn started_with_frame(
        manager: &TelemetryManager,
        mock: &MockServer,
    ) -> mpsc::UnboundedReceiver<(Instant, TelemetryEvent)> {
        let (sink, mut rx) = collecting_sink();
        manager.start_with(&mock.addr().to_string(), "", sink);
        assert!(
            wait_for(&mut rx, Duration::from_secs(2), |e| matches!(
                e,
                TelemetryEvent::Frame(_)
            ))
            .await,
            "no frame within 2 s"
        );
        rx
    }

    fn changing_mock() -> Vec<TelemetryStreamResponse> {
        (0..200).map(|i| health_frame(i as f32 % 100.0)).collect()
    }

    #[tokio::test]
    async fn superseded_forwarder_neither_writes_nor_emits() {
        let (senders, receivers) = stream::channels();
        let (sink, mut rx) = collecting_sink();
        let last = Arc::new(Mutex::new(Last {
            generation: 7,
            ..Last::default()
        }));
        let task = tokio::spawn(forward(
            receivers.frames,
            receivers.status,
            publisher(&last, 7, sink),
        ));
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(
            drain(&mut rx),
            vec![TelemetryEvent::Status(TelemetryStatus::Waiting)]
        );

        // stop()/restart bumped the generation, but the abort hasn't landed.
        {
            let mut l = last.lock().unwrap();
            l.generation = 8;
            l.status = TelemetryStatus::Off;
        }
        senders.status.send_replace(ConnectionStatus::Connected);
        senders.frames.send_replace(Some(health_frame(5.0)));
        tokio::time::sleep(Duration::from_millis(20)).await;

        assert_eq!(drain(&mut rx), vec![], "stale run emitted");
        let l = last.lock().unwrap();
        assert_eq!((l.status, l.snapshot.clone()), (TelemetryStatus::Off, None));
        drop(l);
        assert!(task.is_finished(), "stale forwarder should exit");
    }

    #[tokio::test]
    async fn restart_clears_previous_snapshot() {
        let mock = MockServer::builder()
            .frames(changing_mock())
            .interval(Duration::from_millis(20))
            .start()
            .await;
        let manager = TelemetryManager::default();
        let _rx = started_with_frame(&manager, &mock).await;
        assert!(manager.current().1.is_some());

        let (sink, _rx2) = collecting_sink();
        manager.start_with(&mock.addr().to_string(), "", sink);
        assert_eq!(manager.current(), (TelemetryStatus::Waiting, None));
        manager.stop();
    }

    #[tokio::test]
    async fn restart_silences_previous_run() {
        let mock = MockServer::builder()
            .frames(changing_mock())
            .interval(Duration::from_millis(20))
            .start()
            .await;
        let manager = TelemetryManager::default();
        let mut old_rx = started_with_frame(&manager, &mock).await;
        let mut new_rx = started_with_frame(&manager, &mock).await;
        drain(&mut old_rx);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(drain(&mut old_rx), vec![], "old run still emitting");
        assert!(!drain(&mut new_rx).is_empty(), "new run silent");
        manager.stop();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(
            drain(&mut new_rx),
            vec![TelemetryEvent::Status(TelemetryStatus::Off)],
            "nothing after Off"
        );
        assert_eq!(manager.current(), (TelemetryStatus::Off, None));
    }
}
