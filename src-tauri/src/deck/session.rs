//! The transport-independent deck session and the hub that feeds it.
//!
//! The hub turns the live SDK session into a [`Feed`] (status, catalog fields,
//! context, page, allowlist) at most every [`FIELD_INTERVAL`]. Each connected
//! client runs one session task: it authenticates remote clients, then sends
//! `hello` and only what changed, and passes presses to the action gateway.

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use chrono::Utc;
use sc_telemetry_client::stream::{ActionsReceiver, ContractReceiver, Receivers};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{sleep_until, timeout_at, Instant};

use super::actions::{allowed_from, ActionGateway, AllowedAction, PressStatus};
use super::context::{context_from_frame, resolve_page, GameContext};
use super::contract::ContractInfo;
use super::fields::{read_fields, DeltaTracker, FieldValue};
use super::layout::{field_ids, Layout};
use super::pairing::{new_device_token, token_matches, PairError, Pairing, PairingOffer};
use super::protocol::{field_meta, AuthFailure, ClientMsg, FieldMeta, ServerMsg, PROTOCOL_VERSION};
use super::settings::{DeckSettingsStore, PairedDevice};
use crate::telemetry::{map_status, TelemetryStatus};

/// Field deltas go out at most this often (10 Hz).
pub const FIELD_INTERVAL: Duration = Duration::from_millis(100);
/// A connected game that sent no frame for this long counts as stale.
const STALE_AFTER: Duration = Duration::from_secs(5);
/// A remote client must authenticate within this time. Long enough to type a
/// pairing code; the pair screen reconnects on its own after a timeout.
const AUTH_TIMEOUT: Duration = Duration::from_secs(60);
/// A press still queued after this long is dropped unsent ([`PressStatus::Expired`]):
/// the client stops waiting for it after a few seconds, and a re-tap must not end up
/// as a second action in the game.
pub(crate) const PRESS_MAX_AGE: Duration = Duration::from_secs(2);
/// `last_seen` is saved at most this often per session.
const LAST_SEEN_EVERY: Duration = Duration::from_secs(60);
/// Gateway client id of the Cockpit window.
pub const LOCAL_CLIENT_ID: &str = "local";
const MAX_TOKEN_LEN: usize = 128;
const MAX_PRESS_ID_LEN: usize = 64;
const MAX_ACTION_LEN: usize = 128;
const MAX_DEVICE_NAME: usize = 64;
const PRESS_QUEUE: usize = 32;

/// Changes the settings UI shows live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubEvent {
    /// A device completed pairing.
    Paired { device_id: String, name: String },
    /// The device list changed, or a device came online or went offline.
    DevicesChanged,
    /// Too many wrong codes: the offer is locked until the user starts a new one.
    PairingLocked,
}

/// Who is connecting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// A browser in the LAN; must authenticate or pair first.
    Remote { peer: SocketAddr },
    /// The Cockpit window; pre-authenticated.
    Local,
}

/// The transport's ends of one session. Dropping `to_session` ends the
/// session; `from_session` yields `None` once the session has ended.
pub struct SessionHandle {
    pub to_session: mpsc::Sender<ClientMsg>,
    pub from_session: mpsc::Receiver<ServerMsg>,
}

/// What every session shows, derived from the live game session.
#[derive(Debug, Clone, PartialEq)]
pub struct Feed {
    pub status: TelemetryStatus,
    pub fields: Arc<BTreeMap<String, FieldValue>>,
    pub context: GameContext,
    pub page: Option<String>,
    pub actions: Arc<Vec<AllowedAction>>,
    /// `None` when the player tracks no contract.
    pub contract: Option<Arc<ContractInfo>>,
}

impl Default for Feed {
    fn default() -> Self {
        Self {
            status: TelemetryStatus::Off,
            fields: Arc::default(),
            context: GameContext::default(),
            page: None,
            actions: Arc::default(),
            contract: None,
        }
    }
}

struct Hub {
    gateway: ActionGateway,
    feed: watch::Receiver<Feed>,
    pairing: StdMutex<Pairing>,
    settings: Arc<DeckSettingsStore>,
    layout: Arc<Layout>,
    field_meta: Vec<FieldMeta>,
    revoked: broadcast::Sender<String>,
    events: broadcast::Sender<HubEvent>,
    /// Live authenticated sessions per paired device.
    online: StdMutex<HashMap<String, usize>>,
    /// Bumped when settings that `hello` carries change.
    hello_epoch: watch::Sender<u64>,
    pump: JoinHandle<()>,
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.pump.abort();
    }
}

/// Shared by the LAN server and the Cockpit bridge. Cheap to clone.
#[derive(Clone)]
pub struct DeckHub {
    inner: Arc<Hub>,
}

impl DeckHub {
    /// Must be called inside a tokio runtime (it spawns the feed pump).
    pub fn new(
        session: watch::Receiver<Option<Receivers>>,
        settings: Arc<DeckSettingsStore>,
        layout: Layout,
    ) -> Self {
        let layout = Arc::new(layout);
        let (feed_tx, feed) = watch::channel(Feed::default());
        let pump = tokio::spawn(pump(session.clone(), layout.clone(), feed_tx));
        Self {
            inner: Arc::new(Hub {
                gateway: ActionGateway::new(session),
                feed,
                pairing: StdMutex::new(Pairing::default()),
                settings,
                field_meta: field_meta(&layout),
                layout,
                revoked: broadcast::channel(16).0,
                events: broadcast::channel(32).0,
                online: StdMutex::default(),
                hello_epoch: watch::channel(0).0,
                pump,
            }),
        }
    }

    /// Starts a session task for one client.
    pub fn connect(&self, transport: Transport) -> SessionHandle {
        let (to_session, client_rx) = mpsc::channel(32);
        let (server_tx, from_session) = mpsc::channel(64);
        tokio::spawn(run_session(self.inner.clone(), transport, client_rx, server_tx));
        SessionHandle { to_session, from_session }
    }

    /// Starts a new pairing offer (replaces any previous one, unlocks).
    pub fn start_pairing(&self) -> PairingOffer {
        self.inner.pairing().start(Utc::now())
    }

    pub fn cancel_pairing(&self) {
        self.inner.pairing().cancel();
    }

    /// Removes a paired device and closes its live sessions. Returns whether it existed.
    pub fn revoke_device(&self, device_id: &str) -> Result<bool, String> {
        let removed = self.inner.settings.update(|s| {
            let before = s.devices.len();
            s.devices.retain(|d| d.id != device_id);
            s.devices.len() != before
        })?;
        if removed {
            log::info!("deck: device {device_id} revoked");
            let _ = self.inner.revoked.send(device_id.to_owned());
            self.inner.event(HubEvent::DevicesChanged);
        }
        Ok(removed)
    }

    /// Removes every paired device and closes their live sessions.
    pub fn revoke_all_devices(&self) -> Result<(), String> {
        let removed = self.inner.settings.update(|s| std::mem::take(&mut s.devices))?;
        if !removed.is_empty() {
            log::info!("deck: all {} device(s) revoked", removed.len());
            for device in removed {
                let _ = self.inner.revoked.send(device.id);
            }
            self.inner.event(HubEvent::DevicesChanged);
        }
        Ok(())
    }

    /// Renames a paired device (sanitised like a name sent at pairing). Returns whether it existed.
    pub fn rename_device(&self, device_id: &str, name: &str) -> Result<bool, String> {
        let name = device_name_from(name);
        let renamed = self.inner.settings.update(|s| {
            s.devices
                .iter_mut()
                .find(|d| d.id == device_id)
                .map(|d| d.name = name)
                .is_some()
        })?;
        if renamed {
            self.inner.event(HubEvent::DevicesChanged);
        }
        Ok(renamed)
    }

    /// Ids of paired devices with at least one live session.
    pub fn online_devices(&self) -> Vec<String> {
        self.inner.online().keys().cloned().collect()
    }

    /// Pairing and device-list changes, for the settings UI.
    pub fn events(&self) -> broadcast::Receiver<HubEvent> {
        self.inner.events.subscribe()
    }

    /// Makes every session resend `hello` (e.g. after `actions_enabled` changed).
    pub fn notify_settings_changed(&self) {
        self.inner.hello_epoch.send_modify(|n| *n = n.wrapping_add(1));
    }

    #[cfg(test)]
    pub(crate) fn gateway(&self) -> ActionGateway {
        self.inner.gateway.clone()
    }

    #[cfg(test)]
    pub(crate) fn feed(&self) -> watch::Receiver<Feed> {
        self.inner.feed.clone()
    }
}

impl Hub {
    fn event(&self, event: HubEvent) {
        // No receiver (settings UI not wired yet) is fine.
        let _ = self.events.send(event);
    }

    fn online(&self) -> std::sync::MutexGuard<'_, HashMap<String, usize>> {
        self.online.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Marks a device online until the returned guard drops.
    fn go_online(self: &Arc<Self>, device_id: &str) -> Online {
        let first = {
            let mut online = self.online();
            let n = online.entry(device_id.to_owned()).or_default();
            *n += 1;
            *n == 1
        };
        if first {
            self.event(HubEvent::DevicesChanged);
        }
        Online {
            hub: self.clone(),
            device_id: device_id.to_owned(),
        }
    }

    fn pairing(&self) -> std::sync::MutexGuard<'_, Pairing> {
        self.pairing.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn device_for_token(&self, token: &str) -> Option<String> {
        if token.is_empty() || token.len() > MAX_TOKEN_LEN {
            return None;
        }
        // Compare against every device so timing does not reveal the position.
        let mut found = None;
        for device in self.settings.get().devices {
            if token_matches(token, &device.token_sha256) && found.is_none() {
                found = Some(device.id);
            }
        }
        found
    }

    fn device_exists(&self, device_id: &str) -> bool {
        self.settings.get().devices.iter().any(|d| d.id == device_id)
    }

    /// Redeems the offer (atomically, under the pairing lock) and stores a new device.
    fn pair(&self, secret_or_code: &str, device_name: &str) -> Result<(String, String), AuthFailure> {
        let (redeemed, was_locked) = {
            let mut pairing = self.pairing();
            let was_locked = pairing.is_locked();
            (pairing.redeem(secret_or_code, Utc::now()), was_locked)
        };
        redeemed.map_err(|e| match e {
            PairError::Expired => AuthFailure::Expired,
            PairError::Locked => {
                // Only the attempt that locks the offer reports it.
                if !was_locked {
                    self.event(HubEvent::PairingLocked);
                }
                AuthFailure::Locked
            }
            PairError::Invalid => AuthFailure::InvalidCode,
            PairError::NoOffer => AuthFailure::NoPairing,
        })?;
        let (token, token_sha256) = new_device_token();
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now();
        let device = PairedDevice {
            id: id.clone(),
            name: device_name_from(device_name),
            token_sha256,
            paired_at: now,
            last_seen: Some(now),
        };
        log::info!("deck: paired device {id} ({})", device.name);
        let name = device.name.clone();
        self.settings.update(|s| s.devices.push(device)).map_err(|e| {
            log::error!("deck: cannot save paired device: {e}");
            AuthFailure::Internal
        })?;
        self.event(HubEvent::Paired {
            device_id: id.clone(),
            name,
        });
        self.event(HubEvent::DevicesChanged);
        Ok((token, id))
    }

    fn touch_last_seen(&self, device_id: &str) {
        let now = Utc::now();
        let result = self.settings.update(|s| {
            if let Some(d) = s.devices.iter_mut().find(|d| d.id == device_id) {
                d.last_seen = Some(now);
            }
        });
        if let Err(e) = result {
            log::warn!("deck: cannot save last_seen: {e}");
        }
    }
}

/// One live session of a paired device; going offline when the last one drops.
struct Online {
    hub: Arc<Hub>,
    device_id: String,
}

impl Drop for Online {
    fn drop(&mut self) {
        let last = {
            let mut online = self.hub.online();
            match online.get_mut(&self.device_id) {
                Some(n) if *n > 1 => {
                    *n -= 1;
                    false
                }
                Some(_) => {
                    online.remove(&self.device_id);
                    true
                }
                None => false,
            }
        };
        if last {
            self.hub.event(HubEvent::DevicesChanged);
        }
    }
}

/// Untrusted, persisted and shown in the UI: trimmed, no control characters, capped.
fn device_name_from(raw: &str) -> String {
    let name: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_DEVICE_NAME)
        .collect::<String>()
        .trim()
        .to_owned();
    if name.is_empty() {
        "Tablet".to_owned()
    } else {
        name
    }
}

// ---------------------------------------------------------------------------
// Feed pump

async fn pump(
    mut session: watch::Receiver<Option<Receivers>>,
    layout: Arc<Layout>,
    feed: watch::Sender<Feed>,
) {
    let ids: Vec<&str> = field_ids(&layout);
    loop {
        // Clone out; never hold the borrow across an await.
        let current = session.borrow_and_update().clone();
        match current {
            Some(receivers) => {
                if !follow(&mut session, receivers, &ids, &layout, &feed).await {
                    return;
                }
            }
            None => {
                feed.send_modify(|f| {
                    f.status = TelemetryStatus::Off;
                    f.actions = Arc::default();
                    f.contract = None;
                });
                if session.changed().await.is_err() {
                    return;
                }
            }
        }
    }
}

/// Follows one SDK session until the outer session changes. Returns `false`
/// when the outer session sender is gone.
async fn follow(
    session: &mut watch::Receiver<Option<Receivers>>,
    receivers: Receivers,
    ids: &[&str],
    layout: &Layout,
    feed: &watch::Sender<Feed>,
) -> bool {
    let Receivers {
        mut frames,
        mut status,
        mut actions,
        mut contract,
        ..
    } = receivers;
    // A dropped inner sender makes `changed()` fail forever: stop selecting on it.
    let (mut frames_live, mut status_live, mut actions_live, mut contract_live) = (true, true, true, true);
    let mut conn = map_status(&status.borrow_and_update());
    let mut stale = false;
    let mut pending = frames.borrow_and_update().is_some();
    let mut next_fields = Instant::now();
    let mut last_frame = Instant::now();
    publish_actions(feed, &mut actions);
    publish_contract(feed, &mut contract);
    publish_status(feed, conn, stale);

    loop {
        tokio::select! {
            changed = session.changed() => return changed.is_ok(),
            changed = status.changed(), if status_live => match changed {
                Ok(()) => {
                    let now = map_status(&status.borrow_and_update());
                    if now != conn {
                        conn = now;
                        stale = false;
                        last_frame = Instant::now();
                        publish_status(feed, conn, stale);
                    }
                }
                Err(_) => status_live = false,
            },
            changed = actions.changed(), if actions_live => match changed {
                Ok(()) => publish_actions(feed, &mut actions),
                Err(_) => actions_live = false,
            },
            changed = contract.changed(), if contract_live => match changed {
                Ok(()) => publish_contract(feed, &mut contract),
                Err(_) => contract_live = false,
            },
            changed = frames.changed(), if frames_live && !pending => match changed {
                Ok(()) => pending = true,
                Err(_) => frames_live = false,
            },
            () = sleep_until(next_fields), if pending => {
                pending = false;
                let now = Instant::now();
                next_fields = now + FIELD_INTERVAL;
                let sample = frames
                    .borrow_and_update()
                    .as_ref()
                    .map(|f| (read_fields(f, ids), context_from_frame(f)));
                if let Some((fields, context)) = sample {
                    last_frame = now;
                    let page = resolve_page(&context, layout);
                    feed.send_modify(|f| {
                        f.fields = Arc::new(fields);
                        f.context = context;
                        f.page = page;
                    });
                    if stale {
                        stale = false;
                        publish_status(feed, conn, stale);
                    }
                }
            },
            () = sleep_until(last_frame + STALE_AFTER), if conn == TelemetryStatus::Connected && !stale => {
                stale = true;
                publish_status(feed, conn, stale);
            },
        }
    }
}

fn publish_status(feed: &watch::Sender<Feed>, conn: TelemetryStatus, stale: bool) {
    let status = if stale { TelemetryStatus::Stale } else { conn };
    feed.send_if_modified(|f| std::mem::replace(&mut f.status, status) != status);
}

fn publish_actions(
    feed: &watch::Sender<Feed>,
    actions: &mut ActionsReceiver,
) {
    let list = actions.borrow_and_update().as_deref().map(allowed_from).unwrap_or_default();
    feed.send_if_modified(|f| {
        if *f.actions == list {
            return false;
        }
        f.actions = Arc::new(list);
        true
    });
}

fn publish_contract(feed: &watch::Sender<Feed>, contract: &mut ContractReceiver) {
    let now = contract.borrow_and_update().current().map(|c| Arc::new(ContractInfo::from(c)));
    feed.send_if_modified(|f| {
        if f.contract == now {
            return false;
        }
        f.contract = now;
        true
    });
}

// ---------------------------------------------------------------------------
// Session

async fn run_session(
    hub: Arc<Hub>,
    transport: Transport,
    mut rx: mpsc::Receiver<ClientMsg>,
    tx: mpsc::Sender<ServerMsg>,
) {
    // Subscribe before looking up the token, so a revoke cannot slip in between.
    let revoked = hub.revoked.subscribe();
    let (client_id, remote) = match transport {
        Transport::Local => (LOCAL_CLIENT_ID.to_owned(), false),
        Transport::Remote { peer } => match authenticate(&hub, &mut rx, &tx).await {
            Some(id) => {
                log::info!("deck: device {id} connected from {peer}");
                (id, true)
            }
            None => return,
        },
    };
    // Online for the settings UI until the session ends (any exit path).
    let _online = remote.then(|| hub.go_online(&client_id));
    let session = Session {
        feed: hub.feed.clone(),
        hello_epoch: hub.hello_epoch.subscribe(),
        hub,
        client_id,
        remote,
        tx,
        tracker: DeltaTracker::new(),
        sent: Sent::default(),
        last_seen_saved: None,
    };
    session.serve(rx, revoked).await;
}

/// The auth exchange. Nothing but `auth_failed`/`paired` is sent before it succeeds.
async fn authenticate(
    hub: &Hub,
    rx: &mut mpsc::Receiver<ClientMsg>,
    tx: &mpsc::Sender<ServerMsg>,
) -> Option<String> {
    let deadline = Instant::now() + AUTH_TIMEOUT;
    let fail = |reason| ServerMsg::AuthFailed { reason };
    loop {
        let msg = timeout_at(deadline, rx.recv()).await.ok().flatten()?;
        match msg {
            ClientMsg::Auth { token } => {
                return match hub.device_for_token(&token) {
                    Some(id) => {
                        hub.touch_last_seen(&id);
                        Some(id)
                    }
                    None => {
                        log::info!("deck: rejected unknown device token");
                        let _ = tx.send(fail(AuthFailure::InvalidToken)).await;
                        None
                    }
                };
            }
            ClientMsg::Pair {
                secret_or_code,
                device_name,
            } => match hub.pair(&secret_or_code, &device_name) {
                Ok((token, device_id)) => {
                    let paired = ServerMsg::Paired {
                        token,
                        device_id: device_id.clone(),
                    };
                    tx.send(paired).await.ok()?;
                    return Some(device_id);
                }
                Err(reason) => {
                    log::info!("deck: pairing attempt failed: {reason:?}");
                    tx.send(fail(reason)).await.ok()?;
                }
            },
            ClientMsg::Press { .. } | ClientMsg::Page { .. } => {
                let _ = tx.send(fail(AuthFailure::Unauthenticated)).await;
                return None;
            }
        }
    }
}

/// What this client was last sent.
#[derive(Default)]
struct Sent {
    status: Option<TelemetryStatus>,
    actions: Option<Arc<Vec<AllowedAction>>>,
    context: Option<(Option<String>, GameContext)>,
    contract: Option<Option<Arc<ContractInfo>>>,
}

struct Session {
    hub: Arc<Hub>,
    feed: watch::Receiver<Feed>,
    hello_epoch: watch::Receiver<u64>,
    client_id: String,
    remote: bool,
    tx: mpsc::Sender<ServerMsg>,
    tracker: DeltaTracker,
    sent: Sent,
    last_seen_saved: Option<Instant>,
}

impl Session {
    async fn serve(mut self, mut rx: mpsc::Receiver<ClientMsg>, mut revoked: broadcast::Receiver<String>) {
        if self.remote {
            self.last_seen_saved = Some(Instant::now()); // saved during auth
        }
        let (press_tx, press_rx) = mpsc::channel(PRESS_QUEUE);
        // Tripped when `serve` returns for any reason: queued presses are then dropped.
        let (ended_tx, ended) = watch::channel(false);
        let _ended = EndGuard(ended_tx);
        tokio::spawn(press_worker(
            self.hub.clone(),
            self.client_id.clone(),
            self.remote,
            ended,
            press_rx,
            // Weak: once the session ends, the transport closes without waiting for a
            // press still in flight (its result is dropped; the press itself completes).
            self.tx.downgrade(),
        ));
        let feed = self.feed.borrow_and_update().clone();
        if !self.push(&feed).await {
            return;
        }
        let mut revoked_live = true;
        // A display-only tablet sends nothing; keep its last_seen fresh anyway.
        let mut seen = tokio::time::interval_at(Instant::now() + LAST_SEEN_EVERY, LAST_SEEN_EVERY);
        loop {
            tokio::select! {
                _ = seen.tick(), if self.remote => self.touch(),
                msg = rx.recv() => match msg {
                    None => break,
                    Some(msg) => {
                        self.touch();
                        if !self.handle(msg, &press_tx).await {
                            break;
                        }
                    }
                },
                changed = self.feed.changed() => {
                    if changed.is_err() {
                        break;
                    }
                    let feed = self.feed.borrow_and_update().clone();
                    if !self.push(&feed).await {
                        break;
                    }
                },
                changed = self.hello_epoch.changed() => {
                    if changed.is_err() {
                        break;
                    }
                    self.hello_epoch.borrow_and_update();
                    self.sent.actions = None; // forces a fresh hello
                    let feed = self.feed.borrow_and_update().clone();
                    if !self.push(&feed).await {
                        break;
                    }
                },
                id = revoked.recv(), if self.remote && revoked_live => {
                    let gone = match id {
                        Ok(id) => id == self.client_id,
                        Err(broadcast::error::RecvError::Lagged(_)) => !self.hub.device_exists(&self.client_id),
                        Err(broadcast::error::RecvError::Closed) => {
                            revoked_live = false;
                            false
                        }
                    };
                    if gone {
                        log::info!("deck: closing session of revoked device {}", self.client_id);
                        let _ = self.tx.send(ServerMsg::Revoked).await;
                        break;
                    }
                },
            }
        }
    }

    /// Returns `false` when the session should end.
    async fn handle(&mut self, msg: ClientMsg, presses: &mpsc::Sender<Press>) -> bool {
        match msg {
            ClientMsg::Press {
                press_id,
                action,
                hold_ms,
            } => {
                let valid = !press_id.is_empty()
                    && press_id.len() <= MAX_PRESS_ID_LEN
                    && !action.is_empty()
                    && action.len() <= MAX_ACTION_LEN;
                if !valid {
                    return self.send(action_result(press_id, PressStatus::Error)).await;
                }
                let press = Press {
                    press_id,
                    action,
                    hold_ms,
                    queued_at: Instant::now(),
                };
                if let Err(err) = presses.try_send(press) {
                    // Queue full: refuse rather than stall; never retried.
                    let press = match err {
                        mpsc::error::TrySendError::Full(p) | mpsc::error::TrySendError::Closed(p) => p,
                    };
                    return self.send(action_result(press.press_id, PressStatus::RateLimited)).await;
                }
                true
            }
            ClientMsg::Page { name } => {
                log::debug!("deck: {} shows page {name}", self.client_id);
                true
            }
            // Already authenticated: repeated auth/pair messages are ignored.
            ClientMsg::Auth { .. } | ClientMsg::Pair { .. } => true,
        }
    }

    /// Sends `hello` if needed, then status, changed fields, contract and context.
    async fn push(&mut self, feed: &Feed) -> bool {
        if self.sent.actions.as_ref() != Some(&feed.actions) {
            let hello = ServerMsg::Hello {
                protocol: PROTOCOL_VERSION,
                layout: (*self.hub.layout).clone(),
                fields: self.hub.field_meta.clone(),
                actions: (*feed.actions).clone(),
                status: feed.status,
                actions_enabled: self.hub.settings.get().actions_enabled,
            };
            if !self.send(hello).await {
                return false;
            }
            // A hello is a full resync.
            self.sent = Sent {
                status: Some(feed.status),
                actions: Some(feed.actions.clone()),
                context: None,
                contract: None,
            };
            self.tracker = DeltaTracker::new();
        } else if self.sent.status != Some(feed.status) {
            self.sent.status = Some(feed.status);
            if !self.send(ServerMsg::Status { status: feed.status }).await {
                return false;
            }
        }
        let values = self.tracker.diff((*feed.fields).clone());
        if !values.is_empty() && !self.send(ServerMsg::Fields { values }).await {
            return false;
        }
        if self.sent.contract.as_ref() != Some(&feed.contract) {
            self.sent.contract = Some(feed.contract.clone());
            let msg = ServerMsg::Contract {
                contract: feed.contract.as_deref().cloned(),
                now_unix_ms: Utc::now().timestamp_millis(),
            };
            if !self.send(msg).await {
                return false;
            }
        }
        let context = (feed.page.clone(), feed.context.clone());
        if self.sent.context.as_ref() != Some(&context) {
            self.sent.context = Some(context.clone());
            let (page, context) = context;
            return self.send(ServerMsg::Context { page, context }).await;
        }
        true
    }

    async fn send(&self, msg: ServerMsg) -> bool {
        self.tx.send(msg).await.is_ok()
    }

    /// Debounced `last_seen` save for paired devices.
    fn touch(&mut self) {
        if !self.remote || self.last_seen_saved.is_some_and(|t| t.elapsed() < LAST_SEEN_EVERY) {
            return;
        }
        self.last_seen_saved = Some(Instant::now());
        self.hub.touch_last_seen(&self.client_id);
    }
}

struct Press {
    press_id: String,
    action: String,
    hold_ms: Option<u32>,
    /// When the session received it; see [`PRESS_MAX_AGE`].
    queued_at: Instant,
}

fn action_result(press_id: String, status: PressStatus) -> ServerMsg {
    ServerMsg::ActionResult { press_id, status }
}

/// Trips the session-ended signal when dropped (every exit path of `serve`).
struct EndGuard(watch::Sender<bool>);

impl Drop for EndGuard {
    fn drop(&mut self) {
        self.0.send_replace(true);
    }
}

/// Feeds one session's presses to the gateway in arrival order. Right before the game
/// call it re-checks that the press is still wanted: once the session has ended or the
/// paired device was removed, actions were switched off, or the press waited longer
/// than [`PRESS_MAX_AGE`], it is dropped, never sent.
async fn press_worker(
    hub: Arc<Hub>,
    client_id: String,
    remote: bool,
    mut ended: watch::Receiver<bool>,
    mut presses: mpsc::Receiver<Press>,
    tx: mpsc::WeakSender<ServerMsg>,
) {
    loop {
        let p = tokio::select! {
            biased;
            _ = ended.wait_for(|e| *e) => break,
            p = presses.recv() => match p {
                Some(p) => p,
                None => break,
            },
        };
        let actions_enabled = || hub.settings.get().actions_enabled;
        let status = if actions_enabled() {
            let refuse = || {
                if *ended.borrow() || (remote && !hub.device_exists(&client_id)) {
                    Some(PressStatus::NotAvailable)
                } else if !actions_enabled() {
                    Some(PressStatus::ActionsDisabled)
                } else if p.queued_at.elapsed() > PRESS_MAX_AGE {
                    Some(PressStatus::Expired)
                } else {
                    None
                }
            };
            hub.gateway
                .press_if(&client_id, &p.press_id, &p.action, p.hold_ms, refuse)
                .await
        } else {
            PressStatus::ActionsDisabled
        };
        if let Some(tx) = tx.upgrade() {
            let _ = tx.send(action_result(p.press_id, status)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::layout::default_layout;
    use sc_telemetry_client::stream::{channels, ConnectionStatus, Senders};
    use sc_telemetry_proto::v1::{ActorFrame, ActorVitals, TelemetryStreamResponse};

    fn heart(rate: f32) -> TelemetryStreamResponse {
        TelemetryStreamResponse {
            actor: Some(ActorFrame {
                vitals: Some(ActorVitals {
                    heart_rate: rate,
                    ..ActorVitals::default()
                }),
                ..ActorFrame::default()
            }),
            ..TelemetryStreamResponse::default()
        }
    }

    fn hub(dir: &tempfile::TempDir) -> (DeckHub, Senders, watch::Sender<Option<Receivers>>) {
        let (senders, receivers) = channels();
        let (session_tx, session_rx) = watch::channel(Some(receivers));
        let store = Arc::new(DeckSettingsStore::open(dir.path().join("deck.json")));
        (DeckHub::new(session_rx, store, default_layout()), senders, session_tx)
    }

    #[tokio::test(start_paused = true)]
    async fn fields_rate_is_at_most_10hz() {
        let dir = tempfile::tempdir().unwrap();
        let (hub, senders, _session) = hub(&dir);
        senders.status.send_replace(ConnectionStatus::Connected);
        let mut handle = hub.connect(Transport::Local);
        let producer = tokio::spawn(async move {
            for i in 0..100u16 {
                senders.frames.send_replace(Some(heart(60.0 + f32::from(i))));
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            senders // keep the senders alive until the end
        });
        let start = Instant::now();
        let mut field_times = Vec::new();
        while let Ok(Some(msg)) = timeout_at(start + Duration::from_millis(1000), handle.from_session.recv()).await {
            if let ServerMsg::Fields { values } = msg {
                if values.contains_key("heart_rate") {
                    field_times.push(Instant::now());
                }
            }
        }
        let _senders = producer.await.unwrap();
        assert!(field_times.len() >= 5, "too few updates: {}", field_times.len());
        assert!(field_times.len() <= 11, "too many updates: {}", field_times.len());
        for pair in field_times.windows(2) {
            assert!(pair[1] - pair[0] >= FIELD_INTERVAL, "{:?}", pair[1] - pair[0]);
        }
    }

    #[tokio::test]
    async fn local_session_is_preauthenticated() {
        let dir = tempfile::tempdir().unwrap();
        let (hub, _senders, _session) = hub(&dir);
        let mut handle = hub.connect(Transport::Local);
        let first = handle.from_session.recv().await.unwrap();
        assert!(matches!(first, ServerMsg::Hello { protocol: 1, .. }), "{first:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn silent_connected_game_turns_stale_then_recovers() {
        let dir = tempfile::tempdir().unwrap();
        let (hub, senders, _session) = hub(&dir);
        let mut feed = hub.feed();
        senders.status.send_replace(ConnectionStatus::Connected);
        feed.wait_for(|f| f.status == TelemetryStatus::Connected).await.unwrap();
        tokio::time::sleep(STALE_AFTER + Duration::from_millis(50)).await;
        assert_eq!(feed.borrow_and_update().status, TelemetryStatus::Stale);
        senders.frames.send_replace(Some(heart(70.0)));
        feed.wait_for(|f| f.status == TelemetryStatus::Connected).await.unwrap();
    }

    #[tokio::test]
    async fn session_flip_none_to_some_resends_status() {
        let dir = tempfile::tempdir().unwrap();
        let (hub, _senders, session) = hub(&dir);
        let mut feed = hub.feed();
        session.send_replace(None);
        feed.wait_for(|f| f.status == TelemetryStatus::Off).await.unwrap();
        let (senders, receivers) = channels();
        senders.status.send_replace(ConnectionStatus::Connected);
        session.send_replace(Some(receivers));
        feed.wait_for(|f| f.status == TelemetryStatus::Connected).await.unwrap();
        // the old SDK senders are gone; the pump must not spin or stop
        drop(senders);
        let (senders, receivers) = channels();
        senders.status.send_replace(ConnectionStatus::Connecting);
        session.send_replace(Some(receivers));
        feed.wait_for(|f| f.status == TelemetryStatus::Waiting).await.unwrap();
    }

    /// The frame is replaced before the pump samples it, as at 20 frames a second: the
    /// details come only once and must still reach the client.
    #[tokio::test(start_paused = true)]
    async fn contract_reaches_the_client_and_is_cleared() {
        use sc_telemetry_proto::v1::{ActorContract, ActorState, ContractDetails};
        async fn next_contract(handle: &mut SessionHandle) -> Option<ContractInfo> {
            loop {
                if let ServerMsg::Contract { contract, .. } = handle.from_session.recv().await.unwrap() {
                    return contract;
                }
            }
        }
        let frame = |tracked: Option<(u32, Option<&str>)>| TelemetryStreamResponse {
            actor: Some(ActorFrame {
                state: Some(ActorState {
                    tracked_contract: tracked.map(|(revision, title)| ActorContract {
                        revision,
                        details: title.map(|t| ContractDetails {
                            title: t.into(),
                            ..ContractDetails::default()
                        }),
                    }),
                    ..ActorState::default()
                }),
                ..ActorFrame::default()
            }),
            ..TelemetryStreamResponse::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let (hub, senders, session) = hub(&dir);
        let send = |f: TelemetryStreamResponse| {
            // as the SDK does it: the contract first, then the frame
            senders.contract.send_if_modified(|c| c.absorb(&f));
            senders.frames.send_replace(Some(f));
        };
        senders.status.send_replace(ConnectionStatus::Connected);
        let mut handle = hub.connect(Transport::Local);
        assert_eq!(next_contract(&mut handle).await, None, "sent after hello even without a contract");

        send(frame(Some((1, Some("Cargo Haul")))));
        send(frame(Some((1, None))));
        let got = next_contract(&mut handle).await.expect("tracked");
        assert_eq!(got.details.unwrap().title.as_deref(), Some("Cargo Haul"));

        send(frame(Some((2, None))));
        assert!(next_contract(&mut handle).await.expect("tracked").updating);

        send(frame(None));
        assert_eq!(next_contract(&mut handle).await, None);

        // A new client gets the current contract at once.
        send(frame(Some((3, Some("Bounty")))));
        assert!(next_contract(&mut handle).await.is_some());
        let mut second = hub.connect(Transport::Local);
        assert!(next_contract(&mut second).await.is_some());

        // Telemetry switched off: no old contract stays behind.
        session.send_replace(None);
        assert_eq!(next_contract(&mut second).await, None);
    }

    #[test]
    fn device_names_are_sanitised() {
        assert_eq!(device_name_from("  iPad\n\u{7}Pro "), "iPadPro");
        assert_eq!(device_name_from(" \t"), "Tablet");
        assert_eq!(device_name_from(&"x".repeat(200)).chars().count(), MAX_DEVICE_NAME);
    }
}
