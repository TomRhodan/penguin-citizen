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

pub mod commands;
pub mod snapshot;
pub mod user_cfg;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use sc_telemetry_client::stream::{self, ConnectionStatus, Dial, GameTask, Receivers};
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

/// Receives every UI event. It runs while the `Last` lock is held, so it must
/// not call back into [`TelemetryManager`] (its locks are not reentrant).
type Sink = Arc<dyn Fn(TelemetryEvent) + Send + Sync>;

/// The sink that forwards events to the Tauri frontend.
fn tauri_sink(app: AppHandle) -> Sink {
    Arc::new(move |ev| {
        let res = match ev {
            TelemetryEvent::Status(s) => app.emit(EVENT_STATUS, s),
            TelemetryEvent::Frame(f) => app.emit(EVENT_FRAME, f),
        };
        if let Err(e) = res {
            log::warn!("telemetry: emit failed: {e}");
        }
    })
}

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
///
/// The sink must not call back into [`TelemetryManager`] (non-reentrant locks).
struct Publisher {
    last: Arc<Mutex<Last>>,
    generation: u64,
    sink: Sink,
    session: Arc<SessionTx>,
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

    /// Publishes the live client's receivers, unless this run has been
    /// superseded. Checked and sent under the `Last` lock (like `stop()`), so
    /// a stale run can't overwrite the `None` of a stop or the next run.
    fn publish_session(&self, receivers: &Receivers) -> bool {
        let last = lock(&self.last);
        if last.generation != self.generation {
            return false;
        }
        self.session.send_replace(Some(receivers.clone()));
        true
    }

    /// Whether this run is still the current one.
    fn is_current(&self) -> bool {
        lock(&self.last).generation == self.generation
    }
}

/// A client task that is aborted when dropped (dropping a bare [`GameTask`]
/// does not stop it). Owned by the supervisor task, so aborting the
/// supervisor also ends every client it spawned.
struct OwnedGame(GameTask);

impl Drop for OwnedGame {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Where the supervisor dials, kept for respawns.
struct Target {
    addr: String,
    passphrase: Option<Passphrase>,
}

impl Target {
    fn spawn(&self, after_rejection: bool) -> (OwnedGame, Receivers) {
        let (senders, receivers) = stream::channels();
        let game = OwnedGame(stream::spawn(
            Dial {
                addr: self.addr.clone(),
                passphrase: self.passphrase.clone(),
                after_rejection,
                fast_until: None,
            },
            senders,
        ));
        (game, receivers)
    }
}

/// The supervisor task (forwarder + the client it owns).
struct Running {
    task: JoinHandle<()>,
}

impl Running {
    fn abort(self) {
        // Dropping the supervisor's future drops its `OwnedGame`, which
        // aborts the client.
        self.task.abort();
    }
}

/// Sender half of the live-session channel.
type SessionTx = watch::Sender<Option<Receivers>>;

#[derive(Default)]
struct Control {
    run: Option<Running>,
    sink: Option<Sink>,
}

/// Owns the telemetry client task; held in Tauri state.
///
/// Lock order: `control` → `last` → the `session` watch (it is only ever sent
/// while `last` is held, so the generation check is atomic with the publish).
/// `control` is held across
/// abort-old → spawn → store, so concurrent `start`/`stop` calls can't leak
/// a client (dropping a `GameTask` does not stop it).
pub struct TelemetryManager {
    control: Mutex<Control>,
    last: Arc<Mutex<Last>>,
    /// The live client's receivers (`None` while stopped / not spawned).
    /// Only sent while holding `last`, with the run's generation checked.
    session: Arc<SessionTx>,
}

impl Default for TelemetryManager {
    fn default() -> Self {
        Self {
            control: Mutex::default(),
            last: Arc::default(),
            session: Arc::new(watch::channel(None).0),
        }
    }
}

impl TelemetryManager {
    /// Starts (or restarts) the client against the game endpoint and emits
    /// events through `app`.
    ///
    /// The sink must not call back into `TelemetryManager` (non-reentrant locks).
    pub fn start(&self, app: AppHandle, passphrase: &str) {
        self.start_with(ENDPOINT, passphrase, tauri_sink(app));
    }

    /// Like [`start`](Self::start) but against another endpoint (demo mode).
    #[cfg_attr(not(feature = "deck-demo"), allow(dead_code))]
    pub fn start_with_endpoint(&self, app: AppHandle, addr: &str, passphrase: &str) {
        self.start_with(addr, passphrase, tauri_sink(app));
    }

    /// The live SDK session: `Some(receivers)` of the current client after
    /// every (re)spawn, `None` while stopped.
    ///
    /// Lock contract: the watch is sent under `last` (order `control` → `last`
    /// → session watch). Consumers must never hold a `watch::Receiver::borrow()`
    /// guard across any `TelemetryManager` call: clone the `Receivers` out of
    /// the borrow first.
    // consumed by the deck server (Task 6)
    #[allow(dead_code)]
    pub fn session(&self) -> watch::Receiver<Option<Receivers>> {
        self.session.subscribe()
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
            // The old client is gone (aborted above).
            self.session.send_replace(None);
            last.generation
        };
        let publisher = Publisher {
            last: self.last.clone(),
            generation,
            sink,
            session: self.session.clone(),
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

        let target = Target {
            addr: addr.to_string(),
            passphrase,
        };
        let (game, receivers) = target.spawn(false);
        publisher.publish_session(&receivers);
        let task = tokio::spawn(supervise(game, receivers, target, publisher));
        log::info!("telemetry: client started for {addr}");
        control.run = Some(Running { task });
    }

    /// Stops the client and reports `Off`.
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
        self.session.send_replace(None);
        last.status = TelemetryStatus::Off;
        last.snapshot = None;
        // Emitted under the lock: no superseded forwarder can slip in after.
        sink(TelemetryEvent::Status(TelemetryStatus::Off));
    }

    /// Last known status and snapshot.
    pub fn current(&self) -> (TelemetryStatus, Option<CockpitSnapshot>) {
        let last = lock(&self.last);
        (last.status, last.snapshot.clone())
    }
}

/// Runs the forwarder over the client and keeps the connection alive across
/// game restarts: after the game rejects the passphrase the SDK client stops
/// dialling for good, so a fresh client is spawned (it waits
/// [`stream::AUTH_RETRY_GAP`] first). The game picks up the right passphrase
/// from USER.cfg on its next start; no user action is needed.
///
/// Never touches `TelemetryManager::control`; it only publishes through its
/// own generation, so `stop()`/restart (which abort this task) can't race it.
async fn supervise(
    mut game: OwnedGame,
    mut receivers: Receivers,
    target: Target,
    publisher: Publisher,
) {
    let mut forwarder = Forwarder::new(publisher);
    let mut rejections: u32 = 0;
    loop {
        let exit = forwarder.run(receivers.frames, receivers.status).await;
        if exit != Exit::Rejected || !forwarder.publisher.is_current() {
            return;
        }
        drop(game); // aborts the rejected client
        if std::mem::take(&mut forwarder.saw_connected) {
            rejections = 0;
        }
        // Retrying the same passphrase only feeds the game's throttle: back
        // off on top of the SDK's own AUTH_RETRY_GAP. No lock is held here,
        // and an abort (stop/restart) during the sleep drops this future
        // before anything is spawned.
        let extra = rejection_backoff(rejections).saturating_sub(stream::AUTH_RETRY_GAP);
        rejections = rejections.saturating_add(1);
        tokio::time::sleep(extra).await;
        if !forwarder.publisher.is_current() {
            return;
        }
        (game, receivers) = target.spawn(true);
        // A superseded run must not publish; it is about to return anyway.
        if !forwarder.publisher.publish_session(&receivers) {
            return;
        }
    }
}

/// Upper bound for the gap between two rejected dials.
const REJECTION_BACKOFF_MAX: Duration = Duration::from_secs(30);

/// Total gap before redialling after the `n`-th consecutive rejection
/// (0-based): 1 s, 2 s, 4 s, 8 s, 16 s, then 30 s. Includes the SDK's
/// [`stream::AUTH_RETRY_GAP`].
fn rejection_backoff(n: u32) -> Duration {
    stream::AUTH_RETRY_GAP
        .checked_mul(1u32.checked_shl(n).unwrap_or(u32::MAX))
        .map_or(REJECTION_BACKOFF_MAX, |d| d.min(REJECTION_BACKOFF_MAX))
}

/// Why [`Forwarder::run`] returned.
#[derive(Debug, PartialEq, Eq)]
enum Exit {
    /// The generation changed (`stop()` / restart).
    Superseded,
    /// The client task ended (its channels closed).
    Ended,
    /// The game refused the passphrase; this client will not dial again.
    Rejected,
}

/// Bridges the client's watch channels to the UI: status immediately on
/// change, frames through the [`FrameGate`]. Its status memory outlives one
/// client, so a respawn after a rejection doesn't flicker or re-log.
struct Forwarder {
    publisher: Publisher,
    sent_status: Option<TelemetryStatus>,
    /// A session went live since the supervisor last looked (resets backoff).
    saw_connected: bool,
}

impl Forwarder {
    fn new(publisher: Publisher) -> Self {
        Self {
            publisher,
            sent_status: None,
            saw_connected: false,
        }
    }

    /// Publishes the mapped status if it changed; `false` if superseded.
    ///
    /// Only logs/emits when the *mapped* status changes: the client cycles
    /// Connecting/Disconnected on every retry while the game isn't running.
    /// After a rejection, "wrong passphrase" stays until a session is live,
    /// even though the respawned client goes through Connecting again.
    fn on_status(&mut self, raw: &ConnectionStatus) -> bool {
        let mut mapped = map_status(raw);
        if mapped == TelemetryStatus::Waiting
            && self.sent_status == Some(TelemetryStatus::WrongPassphrase)
        {
            mapped = TelemetryStatus::WrongPassphrase;
        }
        if self.sent_status == Some(mapped) {
            return true;
        }
        self.sent_status = Some(mapped);
        if mapped == TelemetryStatus::Connected {
            self.saw_connected = true;
        }
        self.publisher.publish(|last| {
            log::info!("telemetry: status {mapped:?} ({raw:?})");
            last.status = mapped;
            Some(TelemetryEvent::Status(mapped))
        })
    }

    /// Forwards one client's channels until it is superseded, ends, or is
    /// rejected.
    async fn run(
        &mut self,
        mut frames: watch::Receiver<Option<TelemetryStreamResponse>>,
        mut status: watch::Receiver<ConnectionStatus>,
    ) -> Exit {
        let mut gate = FrameGate::default();

        if !self.on_status(&status.borrow_and_update()) {
            return Exit::Superseded;
        }
        if *status.borrow() == ConnectionStatus::Unauthenticated {
            return Exit::Rejected;
        }

        loop {
            let deadline = gate.deadline();
            tokio::select! {
                changed = status.changed() => {
                    // Either way the newest value is readable; a closed
                    // channel means the client task ended.
                    let raw = status.borrow_and_update().clone();
                    if !self.on_status(&raw) {
                        return Exit::Superseded;
                    }
                    if raw == ConnectionStatus::Unauthenticated {
                        // The SDK client never dials again after this.
                        return Exit::Rejected;
                    }
                    if changed.is_err() {
                        return Exit::Ended;
                    }
                }
                changed = frames.changed() => {
                    if changed.is_err() {
                        let raw = status.borrow_and_update().clone();
                        return if self.on_status(&raw) { Exit::Ended } else { Exit::Superseded };
                    }
                    let snap = frames.borrow_and_update().as_ref().map(snapshot_from_frame);
                    let now = Instant::now();
                    let current = self.publisher.publish(|last| {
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
                        return Exit::Superseded;
                    }
                }
                _ = sleep_until_opt(deadline), if deadline.is_some() => {
                    let current = self
                        .publisher
                        .publish(|_| gate.flush(Instant::now()).map(TelemetryEvent::Frame));
                    if !current {
                        return Exit::Superseded;
                    }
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
    use sc_telemetry_client::stream::AUTH_RETRY_GAP;
    use sc_telemetry_mock::{sample_frames, MockServer};
    use sc_telemetry_proto::v1::{ActorFrame, ActorVitals, Gauge};
    use tokio::sync::mpsc;

    fn snap(health: f32) -> CockpitSnapshot {
        CockpitSnapshot {
            health: Some(health),
            ..Default::default()
        }
    }

    // ── rejection backoff ──

    #[test]
    fn rejection_backoff_doubles_up_to_30s() {
        let secs = |n| rejection_backoff(n).as_secs();
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 10, u32::MAX].map(secs),
            [1, 2, 4, 8, 16, 30, 30, 30]
        );
        // The first retry adds nothing on top of the SDK's own gap.
        assert_eq!(rejection_backoff(0), AUTH_RETRY_GAP);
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
            session: Arc::new(watch::channel(None).0),
        }
    }

    /// Runs a forwarder over manually driven channels.
    fn spawn_forward(receivers: Receivers, publisher: Publisher) -> JoinHandle<Exit> {
        tokio::spawn(async move {
            Forwarder::new(publisher)
                .run(receivers.frames, receivers.status)
                .await
        })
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
        let task = spawn_forward(receivers, publisher(&last, 0, sink));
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
        let task = spawn_forward(receivers, publisher(&last, 0, sink));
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
    async fn recovers_from_wrong_passphrase_without_restart() {
        // The game was started with an old USER.cfg: it rejects our passphrase.
        let mock = MockServer::builder()
            .frames(sample_frames(200))
            .interval(Duration::from_millis(20))
            .passphrase("old-passphrase")
            .start()
            .await;
        let manager = TelemetryManager::default();
        let (sink, mut rx) = collecting_sink();
        manager.start_with(&mock.addr().to_string(), "our-passphrase", sink);
        assert!(
            wait_for(&mut rx, Duration::from_secs(3), |e| *e
                == TelemetryEvent::Status(TelemetryStatus::WrongPassphrase))
            .await,
            "wrong passphrase not reported within 3 s"
        );

        // While retrying, the status stays "wrong passphrase" (no flicker).
        tokio::time::sleep(AUTH_RETRY_GAP * 2 + Duration::from_millis(500)).await;
        assert_eq!(drain(&mut rx), vec![], "status changed while retrying");
        assert_eq!(manager.current().0, TelemetryStatus::WrongPassphrase);
        // Dials at ~0 s and ~1 s; the next waits 2 s (backoff), so not yet.
        assert_eq!(
            mock.counters().rejected_calls,
            2,
            "expected one redial after ~1 s and none during the 2 s backoff: {:?}",
            mock.counters()
        );

        // The game restarts with the right USER.cfg: we connect without start().
        mock.reconfigure(|b| b.passphrase = Some("our-passphrase".into()));
        assert!(
            wait_for(&mut rx, Duration::from_secs(4), |e| *e
                == TelemetryEvent::Status(TelemetryStatus::Connected))
            .await,
            "did not reconnect after the passphrase was accepted"
        );
        assert!(
            wait_for(&mut rx, Duration::from_secs(2), |e| matches!(
                e,
                TelemetryEvent::Frame(_)
            ))
            .await,
            "no frame after reconnect"
        );

        // stop() ends every client the retries spawned.
        mock.reconfigure(|b| b.passphrase = Some("changed-again".into()));
        manager.stop();
        tokio::time::sleep(Duration::from_millis(100)).await;
        let before = mock.counters();
        tokio::time::sleep(AUTH_RETRY_GAP * 2 + Duration::from_millis(500)).await;
        let after = mock.counters();
        assert_eq!(
            (before.stream_opens, before.rejected_calls),
            (after.stream_opens, after.rejected_calls),
            "a client kept dialling after stop()"
        );
        assert_eq!(manager.current(), (TelemetryStatus::Off, None));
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
        let task = spawn_forward(receivers, publisher(&last, 7, sink));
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

    // ── session hub ──

    #[tokio::test]
    async fn session_is_some_after_start_and_none_after_stop() {
        let mock = MockServer::builder()
            .frames(sample_frames(20))
            .passphrase("test-passphrase")
            .start()
            .await;
        let manager = TelemetryManager::default();
        let session = manager.session();
        assert!(session.borrow().is_none());

        let (sink, _rx) = collecting_sink();
        manager.start_with(&mock.addr().to_string(), "test-passphrase", sink);
        assert!(session.borrow().is_some());

        manager.stop();
        assert!(session.borrow().is_none());
    }

    #[tokio::test]
    async fn session_updates_after_rejection_respawn() {
        let mock = MockServer::builder()
            .frames(sample_frames(200))
            .passphrase("old-passphrase")
            .start()
            .await;
        let manager = TelemetryManager::default();
        let mut session = manager.session();
        let (sink, _rx) = collecting_sink();
        manager.start_with(&mock.addr().to_string(), "our-passphrase", sink);
        let first = session.borrow_and_update().clone().expect("initial session");

        // The rejected client is replaced by a fresh one.
        let changed = tokio::time::timeout(Duration::from_secs(5), session.changed()).await;
        assert!(changed.is_ok(), "no respawn published within 5 s");
        let second = session.borrow_and_update().clone().expect("respawned session");
        assert!(!first.frames.same_channel(&second.frames));

        manager.stop();
        assert!(session.borrow().is_none());
    }

    #[tokio::test]
    async fn superseded_run_does_not_publish_session() {
        let last = Arc::new(Mutex::new(Last::default()));
        let (sink, _rx) = collecting_sink();
        let publisher = publisher(&last, 0, sink);
        let mut session = publisher.session.subscribe();
        let (_senders, receivers) = stream::channels();

        assert!(publisher.publish_session(&receivers));
        assert!(session.borrow_and_update().is_some());
        lock(&last).generation = 1; // stop()/restart happened
        publisher.session.send_replace(None);
        assert!(!publisher.publish_session(&receivers));
        assert!(session.borrow().is_none());
    }
}
