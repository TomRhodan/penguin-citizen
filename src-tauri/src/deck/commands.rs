//! Tauri commands for the "Tablet & Handy" settings card, and the deck's place in
//! app state.
//!
//! Every `deck.json` read and write goes through the one shared
//! [`DeckSettingsStore`]; devices are removed only through the hub (so their
//! sockets close). Errors the UI must explain are stable codes:
//!
//! | Code | Meaning |
//! |---|---|
//! | `invalid_port` | port outside 1024–65535 |
//! | `invalid_address` | the chosen address is not an IPv4 LAN address of this PC |
//! | `invalid_host` | the reverse-proxy host is not a hostname |
//! | `host_is_ip` | the reverse-proxy host is an IP (use the plain LAN address) |
//! | `port_in_use` | another program listens on the port (server state) |
//! | `port_forbidden` | the OS refused the port (server state) |
//! | `server_error` | the server could not start for another reason (server state) |
//! | `not_running` | needs the running server (pairing, proxy check) |
//! | `no_public_host` | proxy check without a configured host |
//! | `device_not_found` | rename/remove of an unknown device |
//! | `telemetry_failed` | telemetry could not be enabled (no config yet) |
//! | `settings_save_failed` | `deck.json` could not be written |

use std::net::IpAddr;
use std::sync::{Arc, Mutex as StdMutex};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{broadcast, watch};

use sc_telemetry_client::stream::Receivers;

use super::layout::default_layout;
use super::net::{self, FirewallStatus, LanAddr, ProxyCheck};
use super::server::{self, AssetSource, ServerHandle, TauriAssets};
use super::session::{DeckHub, HubEvent};
use super::settings::{DeckSettings, DeckSettingsStore};
use crate::system_check::FixResult;

/// Whether the LAN server runs; `error` is a code from the table above.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServerState {
    pub ok: bool,
    pub error: Option<String>,
}

impl ServerState {
    fn stopped() -> Self {
        Self { ok: false, error: None }
    }
}

/// A paired device as the settings card shows it (never the token hash).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub paired_at: DateTime<Utc>,
    pub last_seen: Option<DateTime<Utc>>,
    pub online: bool,
}

/// Everything the settings card renders.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeckState {
    pub enabled: bool,
    pub actions_enabled: bool,
    pub running: ServerState,
    /// What the QR code and the main address show (`https://<public_host>/` when set).
    pub url: String,
    /// The plain `http://<ip>:<port>/` address (always works; shown smaller next to a proxy host).
    pub lan_url: String,
    /// LAN addresses of this PC, best first.
    pub addresses: Vec<LanAddr>,
    /// The user's address choice (`None` = automatic).
    pub bind_addr: Option<IpAddr>,
    /// The address actually used in `url`/`lan_url` (forward IP for the reverse proxy).
    pub advertised_ip: IpAddr,
    pub port: u16,
    pub public_host: Option<String>,
    pub devices: Vec<DeviceView>,
}

/// A running pairing offer for the card's QR panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairingView {
    pub url_with_secret: String,
    pub qr_svg: String,
    pub code: String,
    pub expires_at: DateTime<Utc>,
}

/// Payload of `deck-paired`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairedEvent {
    pub device_id: String,
    pub name: String,
}

/// The deck in app state: settings, the hub (lives for the whole app run, so pairing
/// and press dedupe survive server restarts) and the server while enabled.
pub struct DeckManager {
    settings: Arc<DeckSettingsStore>,
    hub: DeckHub,
    /// Held across a whole stop → start, so a restart never races its own listener.
    server: tokio::sync::Mutex<Option<ServerHandle>>,
    running: StdMutex<ServerState>,
}

fn code(code: &str, detail: impl std::fmt::Display) -> String {
    log::warn!("deck: {code}: {detail}");
    code.to_owned()
}

fn saved<T>(result: Result<T, String>) -> Result<T, String> {
    result.map_err(|e| code("settings_save_failed", e))
}

/// Maps `server::start`'s text to a code (detail is logged).
fn server_error_code(error: &str) -> &'static str {
    if error.contains("already in use") {
        "port_in_use"
    } else if error.contains("not allowed") {
        "port_forbidden"
    } else {
        "server_error"
    }
}

/// The address to advertise: the user's choice when it is still one of ours, else the best.
fn advertised_ip(settings: &DeckSettings, addresses: &[LanAddr]) -> IpAddr {
    settings
        .bind_addr
        .filter(|ip| addresses.iter().any(|a| a.ip == *ip))
        .or_else(|| addresses.first().map(|a| a.ip))
        .unwrap_or(net::LOOPBACK)
}

fn device_views(settings: &DeckSettings, online: &[String]) -> Vec<DeviceView> {
    settings
        .devices
        .iter()
        .map(|d| DeviceView {
            id: d.id.clone(),
            name: d.name.clone(),
            paired_at: d.paired_at,
            last_seen: d.last_seen,
            online: online.contains(&d.id),
        })
        .collect()
}

fn build_state(
    settings: &DeckSettings,
    running: ServerState,
    addresses: Vec<LanAddr>,
    online: &[String],
) -> DeckState {
    let ip = advertised_ip(settings, &addresses);
    DeckState {
        enabled: settings.enabled,
        actions_enabled: settings.actions_enabled,
        running,
        url: net::deck_url(settings, ip),
        lan_url: net::lan_url(ip, settings.port),
        addresses,
        bind_addr: settings.bind_addr,
        advertised_ip: ip,
        port: settings.port,
        public_host: settings.public_host.clone(),
        devices: device_views(settings, online),
    }
}

/// The port as the UI sends it (any integer, so out-of-range input still gets `invalid_port`
/// instead of Tauri's argument error).
fn parse_port(port: i64) -> Result<u16, String> {
    u16::try_from(port)
        .ok()
        .filter(|p| net::valid_port(*p))
        .ok_or_else(|| code("invalid_port", port))
}

/// `bind_addr` from the UI: empty = automatic, else an IPv4 address of this PC.
fn parse_bind_addr(input: Option<&str>, addresses: &[LanAddr]) -> Result<Option<IpAddr>, String> {
    let Some(text) = input.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let ip: IpAddr = text.parse().map_err(|e| code("invalid_address", format!("{text}: {e}")))?;
    if !addresses.iter().any(|a| a.ip == ip) {
        return Err(code("invalid_address", format!("{ip} is not a LAN address of this PC")));
    }
    Ok(Some(ip))
}

impl DeckManager {
    /// Must be called inside a tokio runtime (the hub spawns its feed pump).
    pub fn new(settings: Arc<DeckSettingsStore>, session: watch::Receiver<Option<Receivers>>) -> Self {
        let hub = DeckHub::new(session, settings.clone(), default_layout());
        Self {
            settings,
            hub,
            server: tokio::sync::Mutex::new(None),
            running: StdMutex::new(ServerState::stopped()),
        }
    }

    /// The settings store at `~/.config/penguin-citizen/deck.json`.
    pub fn open_settings() -> Arc<DeckSettingsStore> {
        Arc::new(DeckSettingsStore::open_default().unwrap_or_else(|e| {
            let fallback = std::env::temp_dir().join("penguin-citizen-deck.json");
            log::error!("deck: {e}; keeping deck settings in {}", fallback.display());
            DeckSettingsStore::open(fallback)
        }))
    }

    /// The hub, for the Cockpit window's local transport.
    #[allow(dead_code)] // used by the Cockpit bridge (Task 8)
    pub fn hub(&self) -> &DeckHub {
        &self.hub
    }

    pub fn is_enabled(&self) -> bool {
        self.settings.get().enabled
    }

    fn running(&self) -> ServerState {
        self.running.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Stops the server if it runs, then starts it again when enabled. `announce` gets
    /// the new state while the server lock is still held, so concurrent applies are
    /// announced in the order they took effect.
    pub async fn apply_server(
        &self,
        assets: Arc<dyn AssetSource>,
        announce: impl FnOnce(&ServerState),
    ) -> ServerState {
        let mut server = self.server.lock().await;
        if let Some(old) = server.take() {
            old.stop().await;
        }
        let settings = self.settings.get();
        let state = if !settings.enabled {
            ServerState::stopped()
        } else if !net::valid_port(settings.port) {
            ServerState {
                ok: false,
                error: Some(code("invalid_port", format!("stored port {} is not usable", settings.port))),
            }
        } else {
            match server::start(self.hub.clone(), self.settings.clone(), assets).await {
                Ok(handle) => {
                    *server = Some(handle);
                    ServerState { ok: true, error: None }
                }
                Err(e) => {
                    let error = server_error_code(&e);
                    log::error!("deck: server not started ({error}): {e}");
                    ServerState {
                        ok: false,
                        error: Some(error.to_owned()),
                    }
                }
            }
        };
        *self.running.lock().unwrap_or_else(|e| e.into_inner()) = state.clone();
        announce(&state);
        drop(server);
        state
    }

    pub fn state(&self) -> DeckState {
        build_state(
            &self.settings.get(),
            self.running(),
            net::lan_addresses(),
            &self.hub.online_devices(),
        )
    }

    fn devices(&self) -> Vec<DeviceView> {
        device_views(&self.settings.get(), &self.hub.online_devices())
    }
}

/// Restarts (or stops) the server and announces the result as `deck-server`.
async fn apply_and_emit(app: &AppHandle, deck: &DeckManager) -> ServerState {
    deck.apply_server(Arc::new(TauriAssets(app.clone())), |state| {
        if let Err(e) = app.emit("deck-server", state) {
            log::warn!("deck: cannot emit deck-server: {e}");
        }
    })
    .await
}

/// Turns hub events into `deck-paired` / `deck-devices` for the settings card.
async fn forward_events(app: AppHandle, mut events: broadcast::Receiver<HubEvent>) {
    loop {
        let event = match events.recv().await {
            Ok(event) => event,
            // Missed some: the full list is what the UI needs anyway.
            Err(broadcast::error::RecvError::Lagged(_)) => HubEvent::DevicesChanged,
            Err(broadcast::error::RecvError::Closed) => return,
        };
        let deck = app.state::<DeckManager>();
        let sent = match event {
            HubEvent::Paired { device_id, name } => app.emit("deck-paired", PairedEvent { device_id, name }),
            HubEvent::DevicesChanged => app.emit("deck-devices", deck.devices()),
            HubEvent::PairingLocked => app.emit("deck-pairing-locked", ()),
        };
        if let Err(e) = sent {
            log::warn!("deck: cannot emit device event: {e}");
        }
    }
}

/// App startup: puts the deck into app state (after the `TelemetryManager`) and
/// starts the server when it was left enabled.
pub fn setup(app: &tauri::App) {
    let session = app.state::<crate::telemetry::TelemetryManager>().session();
    let deck = {
        // The hub spawns onto the current runtime; Tauri's setup hook is not inside one.
        let rt = tokio::runtime::Handle::try_current()
            .unwrap_or_else(|_| tauri::async_runtime::handle().inner().clone());
        let _guard = rt.enter();
        DeckManager::new(DeckManager::open_settings(), session)
    };
    let events = deck.hub.events();
    let enabled = deck.is_enabled();
    app.manage(deck);

    let handle = app.handle().clone();
    tauri::async_runtime::spawn(forward_events(handle.clone(), events));
    if enabled {
        tauri::async_runtime::spawn(async move {
            let state = apply_and_emit(&handle, &handle.state::<DeckManager>()).await;
            log::info!("deck: enabled at startup, server ok = {}", state.ok);
        });
    }
}

// ---------------------------------------------------------------------------
// Commands

#[tauri::command]
pub async fn deck_get_state(deck: State<'_, DeckManager>) -> Result<DeckState, String> {
    Ok(deck.state())
}

/// On: turns telemetry on too (normal path, no reconnect when it already runs),
/// then starts the server. Off: stops the server; telemetry stays as the user set it.
#[tauri::command]
pub async fn deck_set_enabled(
    app: AppHandle,
    deck: State<'_, DeckManager>,
    enabled: bool,
) -> Result<DeckState, String> {
    if enabled {
        crate::telemetry::commands::ensure_enabled(&app)
            .await
            .map_err(|e| code("telemetry_failed", e))?;
    } else {
        deck.hub.cancel_pairing();
    }
    let was_enabled = saved(deck.settings.update(|s| std::mem::replace(&mut s.enabled, enabled)))?;
    log::info!("deck: enabled = {enabled}");
    // Already on and running: no restart (it would drop every connected tablet).
    if !(enabled && was_enabled && deck.running().ok) {
        apply_and_emit(&app, &deck).await;
    }
    Ok(deck.state())
}

/// The game-actions switch; connected tablets get a fresh `hello`. The USER.cfg
/// cvar follows at the next game launch through Penguin Citizen.
#[tauri::command]
pub async fn deck_set_actions_enabled(deck: State<'_, DeckManager>, enabled: bool) -> Result<DeckState, String> {
    saved(deck.settings.update(|s| s.actions_enabled = enabled))?;
    deck.hub.notify_settings_changed();
    log::info!("deck: actions enabled = {enabled}");
    Ok(deck.state())
}

/// Address choice (empty/`None` = automatic) and port (1024–65535). Restarts the
/// server when the port changed or it is not running.
#[tauri::command]
pub async fn deck_set_network(
    app: AppHandle,
    deck: State<'_, DeckManager>,
    bind_addr: Option<String>,
    port: i64,
) -> Result<DeckState, String> {
    let port = parse_port(port)?;
    let bind_addr = parse_bind_addr(bind_addr.as_deref(), &net::lan_addresses())?;
    let before = deck.settings.get();
    saved(deck.settings.update(|s| {
        s.bind_addr = bind_addr;
        s.port = port;
    }))?;
    if before.enabled && (before.port != port || !deck.running().ok) {
        apply_and_emit(&app, &deck).await;
    }
    Ok(deck.state())
}

/// The reverse-proxy host (`None`/empty clears it). No restart needed: the server
/// reads it per request.
#[tauri::command]
pub async fn deck_set_public_host(deck: State<'_, DeckManager>, host: Option<String>) -> Result<DeckState, String> {
    let host = match host.as_deref().map(str::trim).filter(|h| !h.is_empty()) {
        None => None,
        Some(raw) => Some(net::normalize_public_host(raw).map_err(|e| code(e.code(), raw))?),
    };
    saved(deck.settings.update(|s| s.public_host = host.clone()))?;
    log::info!("deck: public host = {host:?}");
    Ok(deck.state())
}

#[tauri::command]
pub async fn deck_start_pairing(deck: State<'_, DeckManager>) -> Result<PairingView, String> {
    if !deck.running().ok {
        return Err(code("not_running", "pairing needs the running server"));
    }
    let url = deck.state().url;
    let offer = deck.hub.start_pairing();
    let url_with_secret = format!("{url}#pair={}", offer.secret);
    log::info!("deck: pairing started, valid until {}", offer.expires_at);
    Ok(PairingView {
        qr_svg: net::qr_svg(&url_with_secret),
        url_with_secret,
        code: offer.code,
        expires_at: offer.expires_at,
    })
}

#[tauri::command]
pub async fn deck_cancel_pairing(deck: State<'_, DeckManager>) -> Result<(), String> {
    deck.hub.cancel_pairing();
    Ok(())
}

#[tauri::command]
pub async fn deck_rename_device(deck: State<'_, DeckManager>, id: String, name: String) -> Result<DeckState, String> {
    if !saved(deck.hub.rename_device(&id, &name))? {
        return Err(code("device_not_found", id));
    }
    Ok(deck.state())
}

/// Removes the device and closes its live sockets (they get `revoked`).
#[tauri::command]
pub async fn deck_remove_device(deck: State<'_, DeckManager>, id: String) -> Result<DeckState, String> {
    if !saved(deck.hub.revoke_device(&id))? {
        return Err(code("device_not_found", id));
    }
    Ok(deck.state())
}

#[tauri::command]
pub async fn deck_firewall_status(deck: State<'_, DeckManager>) -> Result<FirewallStatus, String> {
    Ok(net::firewall_status(deck.settings.get().port).await)
}

/// Opens the deck port via pkexec (password prompt). The result says what happened.
#[tauri::command]
pub async fn deck_open_firewall(deck: State<'_, DeckManager>) -> Result<FixResult, String> {
    net::open_firewall(deck.settings.get().port).await
}

#[tauri::command]
pub async fn deck_check_proxy(deck: State<'_, DeckManager>) -> Result<ProxyCheck, String> {
    let Some(host) = deck.settings.get().public_host else {
        return Err(code("no_public_host", "proxy check without a host"));
    };
    if !deck.running().ok {
        return Err(code("not_running", "proxy check needs the running server"));
    }
    Ok(net::check_proxy(&host).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::settings::PairedDevice;

    fn addr(ip: &str, default_route: bool) -> LanAddr {
        LanAddr {
            ip: ip.parse().unwrap(),
            iface: "eno1".into(),
            default_route,
        }
    }

    struct NoAssets;
    impl AssetSource for NoAssets {
        fn get(&self, _: &str) -> Option<(Vec<u8>, String)> {
            None
        }
    }

    fn manager(dir: &tempfile::TempDir) -> DeckManager {
        let store = Arc::new(DeckSettingsStore::open(dir.path().join("deck.json")));
        let (_tx, rx) = watch::channel(None);
        DeckManager::new(store, rx)
    }

    #[test]
    fn port_validation_rejects_80_and_0() {
        assert!(!net::valid_port(0));
        assert!(!net::valid_port(80));
        assert!(net::valid_port(2943));
    }

    #[test]
    fn ui_port_input_is_range_checked() {
        for bad in [0, 80, 1023, 65536, -1, i64::MAX] {
            assert_eq!(parse_port(bad), Err("invalid_port".into()), "{bad}");
        }
        assert_eq!(parse_port(1024), Ok(1024));
        assert_eq!(parse_port(65535), Ok(65535));
    }

    #[test]
    fn server_errors_map_to_codes() {
        assert_eq!(server_error_code("Port 2943 is already in use"), "port_in_use");
        assert_eq!(server_error_code("Port 2943 is not allowed (permission denied)"), "port_forbidden");
        assert_eq!(server_error_code("Cannot listen on port 2943: boom"), "server_error");
    }

    #[test]
    fn state_uses_chosen_address_or_best_and_hides_token_hashes() {
        let addresses = vec![addr("192.168.1.10", true), addr("10.0.0.5", false)];
        let mut s = DeckSettings {
            port: 2943,
            devices: vec![PairedDevice {
                id: "d1".into(),
                name: "Pad".into(),
                token_sha256: "secret-hash".into(),
                paired_at: Utc::now(),
                last_seen: None,
            }],
            ..DeckSettings::default()
        };
        let state = build_state(&s, ServerState::stopped(), addresses.clone(), &["d1".into()]);
        assert_eq!(state.url, "http://192.168.1.10:2943/");
        assert!(state.devices[0].online);
        assert!(!serde_json::to_string(&state).unwrap().contains("secret-hash"));

        s.bind_addr = Some("10.0.0.5".parse().unwrap());
        s.public_host = Some("deck.example.de".into());
        let state = build_state(&s, ServerState::stopped(), addresses.clone(), &[]);
        assert_eq!(state.url, "https://deck.example.de/");
        assert_eq!(state.lan_url, "http://10.0.0.5:2943/");
        assert_eq!(state.advertised_ip.to_string(), "10.0.0.5");
        assert!(!state.devices[0].online);

        // a stale choice (address gone) falls back to the best one; none at all → loopback
        s.bind_addr = Some("172.16.0.9".parse().unwrap());
        assert_eq!(build_state(&s, ServerState::stopped(), addresses, &[]).advertised_ip.to_string(), "192.168.1.10");
        assert_eq!(build_state(&s, ServerState::stopped(), vec![], &[]).advertised_ip, net::LOOPBACK);
    }

    #[test]
    fn bind_addr_must_be_one_of_ours() {
        let addresses = vec![addr("192.168.1.10", true)];
        assert_eq!(parse_bind_addr(None, &addresses), Ok(None));
        assert_eq!(parse_bind_addr(Some("  "), &addresses), Ok(None));
        assert_eq!(parse_bind_addr(Some("192.168.1.10"), &addresses), Ok(Some("192.168.1.10".parse().unwrap())));
        assert_eq!(parse_bind_addr(Some("192.168.1.11"), &addresses), Err("invalid_address".into()));
        assert_eq!(parse_bind_addr(Some("nope"), &addresses), Err("invalid_address".into()));
    }

    #[tokio::test]
    async fn server_follows_enabled_and_reports_port_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let deck = manager(&dir);
        let assets: Arc<dyn AssetSource> = Arc::new(NoAssets);

        // disabled: nothing runs; the announced state is the applied one
        let mut announced = None;
        let state = deck.apply_server(assets.clone(), |s| announced = Some(s.clone())).await;
        assert_eq!(state, ServerState::stopped());
        assert_eq!(announced, Some(state));

        // a port someone else holds. Not from the ephemeral range (port 0): once freed, an
        // outgoing connection of a parallel test could take it as its local port.
        let blocker = (20_000..32_000u16)
            .find_map(|p| std::net::TcpListener::bind(("0.0.0.0", p)).ok())
            .expect("a free port below the ephemeral range");
        let taken = blocker.local_addr().unwrap().port();
        deck.settings
            .update(|s| {
                s.enabled = true;
                s.port = taken;
            })
            .unwrap();
        let state = deck.apply_server(assets.clone(), |_| {}).await;
        assert_eq!(state, ServerState { ok: false, error: Some("port_in_use".into()) });
        assert_eq!(deck.state().running, state);

        // freed: starts; a restart on the same port does not trip over its own listener
        drop(blocker);
        assert!(deck.apply_server(assets.clone(), |_| {}).await.ok);
        assert!(deck.apply_server(assets.clone(), |_| {}).await.ok);
        assert_eq!(deck.server.lock().await.as_ref().map(|h| h.local_addr().port()), Some(taken));
        assert!(std::net::TcpStream::connect(("127.0.0.1", taken)).is_ok());

        // a hand-edited port 0 never binds a random port
        deck.settings.update(|s| s.port = 0).unwrap();
        assert_eq!(
            deck.apply_server(assets.clone(), |_| {}).await,
            ServerState { ok: false, error: Some("invalid_port".into()) }
        );
        // the old server was stopped first (another test may reuse the freed port, so no connect check)
        assert!(deck.server.lock().await.is_none(), "old server stopped");

        // disabled again: stopped
        deck.settings.update(|s| s.enabled = false).unwrap();
        assert_eq!(deck.apply_server(assets, |_| {}).await, ServerState::stopped());
    }
}
