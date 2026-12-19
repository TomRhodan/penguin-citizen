//! The LAN server: deck assets, a health probe and the deck WebSocket.
//!
//! Runs only while the deck is enabled. Every request is checked for an
//! allowed peer (from the TCP connection, never from headers) and `Host`;
//! the WebSocket upgrade additionally checks `Origin`.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::connect_info::Connected;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, HOST, ORIGIN};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::serve::IncomingStream;
use axum::{Json, Router};
use serde::Deserialize;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::access::{host_allowed, origin_allowed, peer_allowed};
use super::protocol::ClientMsg;
use super::session::{DeckHub, SessionHandle, Transport};
use super::settings::DeckSettingsStore;

/// Largest accepted WebSocket message; client messages are tiny.
const MAX_WS_MESSAGE: usize = 16 * 1024;
const MAX_NONCE_LEN: usize = 128;
const CSP: &str = "default-src 'self'; connect-src 'self' ws: wss:; img-src 'self' data:; \
                   object-src 'none'; base-uri 'none'; frame-ancestors 'none'";
const NOT_BUILT: &str = "<!doctype html><meta charset=utf-8><title>Penguin Citizen</title>\
                         <p>The deck UI is not built. Run <code>npm run build</code>.</p>";
/// A client that does not take a message within this time is disconnected.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// How long `stop()` waits for the listener and the sockets to finish.
const STOP_TIMEOUT: Duration = Duration::from_secs(2);

/// Deck files (`deck.html` and what it loads).
pub trait AssetSource: Send + Sync {
    /// The bytes and MIME type of `path` (no leading slash), if it exists.
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)>;
}

/// The app's bundled frontend. In dev builds Tauri's resolver itself falls
/// back to reading `frontendDist` (`../dist`), so `npm run build` must have run.
pub struct TauriAssets(pub tauri::AppHandle);

impl AssetSource for TauriAssets {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        self.0
            .asset_resolver()
            .get(path.to_owned())
            .map(|asset| (asset.bytes, asset.mime_type))
    }
}

/// The connection's two ends, taken from the TCP socket.
#[derive(Debug, Clone, Copy)]
pub struct ConnInfo {
    pub peer: SocketAddr,
    /// The address the client dialled: by definition an IP of this machine.
    /// `None` when the socket could not report it; such a connection is refused.
    pub local: Option<SocketAddr>,
}

impl Connected<IncomingStream<'_, TcpListener>> for ConnInfo {
    fn connect_info(stream: IncomingStream<'_, TcpListener>) -> Self {
        let peer = *stream.remote_addr();
        let local = match stream.io().local_addr() {
            Ok(addr) => Some(addr),
            Err(e) => {
                log::warn!("deck: cannot read the local address of a connection from {peer}: {e}");
                None
            }
        };
        Self { peer, local }
    }
}

#[derive(Clone)]
struct AppState {
    hub: DeckHub,
    settings: Arc<DeckSettingsStore>,
    assets: Arc<dyn AssetSource>,
    /// The bound port (Origin checks compare against it).
    port: u16,
    shutdown: watch::Receiver<bool>,
    /// Every clone of the state (server task, sockets) holds one; `stop()` waits until all are gone.
    _live: mpsc::Sender<()>,
}

/// A running server. Dropping it also shuts the server down (without waiting).
pub struct ServerHandle {
    addr: SocketAddr,
    shutdown: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
    drained: mpsc::Receiver<()>,
}

impl ServerHandle {
    #[cfg(test)]
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Closes the listener and every live WebSocket, and waits (bounded) until they are gone.
    pub async fn stop(mut self) {
        self.shutdown.send_replace(true);
        if let Some(task) = self.task.take() {
            if tokio::time::timeout(STOP_TIMEOUT, task).await.is_err() {
                log::warn!("deck: server did not stop in time");
            }
        }
        if tokio::time::timeout(STOP_TIMEOUT, self.drained.recv()).await.is_err() {
            log::warn!("deck: sockets did not close in time");
        }
        log::info!("deck: server on {} stopped", self.addr);
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shutdown.send_replace(true);
    }
}

fn bind_error(port: u16, e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::AddrInUse => format!("Port {port} is already in use"),
        std::io::ErrorKind::PermissionDenied => format!("Port {port} is not allowed (permission denied)"),
        _ => format!("Cannot listen on port {port}: {e}"),
    }
}

/// Binds `0.0.0.0:<settings.port>` and serves until [`ServerHandle::stop`].
pub async fn start(
    hub: DeckHub,
    settings: Arc<DeckSettingsStore>,
    assets: Arc<dyn AssetSource>,
) -> Result<ServerHandle, String> {
    let port = settings.get().port;
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
        .await
        .map_err(|e| bind_error(port, &e))?;
    let addr = listener.local_addr().map_err(|e| bind_error(port, &e))?;
    let (shutdown, shutdown_rx) = watch::channel(false);
    let (live, drained) = mpsc::channel(1);
    let state = AppState {
        hub,
        settings,
        assets,
        port: addr.port(),
        shutdown: shutdown_rx.clone(),
        _live: live,
    };
    let app = router(state);
    let mut stop = shutdown_rx;
    let task = tokio::spawn(async move {
        let served = axum::serve(listener, app.into_make_service_with_connect_info::<ConnInfo>())
            .with_graceful_shutdown(async move {
                let _ = stop.wait_for(|stopped| *stopped).await;
            })
            .await;
        if let Err(e) = served {
            log::error!("deck: server error: {e}");
        }
    });
    log::info!("deck: server listening on {addr}");
    Ok(ServerHandle {
        addr,
        shutdown,
        task: Some(task),
        drained,
    })
}

fn router(state: AppState) -> Router {
    Router::new()
        .route("/ws", get(ws_upgrade))
        .route("/deck-health", get(health))
        .route("/", get(index))
        .route("/{*path}", get(asset))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

fn forbidden() -> Response {
    (StatusCode::FORBIDDEN, "Forbidden").into_response()
}

/// Peer and `Host` checks for every route.
async fn guard(
    State(state): State<AppState>,
    ConnectInfo(conn): ConnectInfo<ConnInfo>,
    request: Request,
    next: Next,
) -> Response {
    let host = request.headers().get(HOST).and_then(|h| h.to_str().ok());
    let public_host = state.settings.get().public_host;
    if !request_allowed(&conn, host, public_host.as_deref()) {
        return forbidden();
    }
    next.run(request).await
}

/// Peer and `Host` checks. Fails closed when the dialled address is unknown.
fn request_allowed(conn: &ConnInfo, host: Option<&str>, public_host: Option<&str>) -> bool {
    if !peer_allowed(conn.peer.ip()) {
        log::warn!("deck: refused peer {}", conn.peer);
        return false;
    }
    let Some(local) = conn.local else {
        log::warn!("deck: refused {} (local address unknown)", conn.peer);
        return false;
    };
    if !host.is_some_and(|h| host_allowed(h, &[local.ip()], public_host)) {
        log::warn!("deck: refused Host {host:?} from {}", conn.peer);
        return false;
    }
    true
}

async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let is_html = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if is_html {
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    headers.insert("content-security-policy", HeaderValue::from_static(CSP));
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    response
}

#[derive(Deserialize)]
struct HealthQuery {
    nonce: String,
}

/// Lets the settings card check that a reverse proxy reaches this app.
async fn health(Query(query): Query<HealthQuery>) -> Response {
    if query.nonce.len() > MAX_NONCE_LEN {
        return StatusCode::BAD_REQUEST.into_response();
    }
    Json(serde_json::json!({ "app": "penguin-citizen", "nonce": query.nonce })).into_response()
}

async fn index(State(state): State<AppState>) -> Response {
    serve_asset(&state, "deck.html")
}

async fn asset(State(state): State<AppState>, Path(path): Path<String>) -> Response {
    serve_asset(&state, &path)
}

fn serve_asset(state: &AppState, path: &str) -> Response {
    let suspicious = path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path.split('/').any(|seg| seg == ".." || seg == ".");
    if suspicious {
        return StatusCode::NOT_FOUND.into_response();
    }
    match state.assets.get(path) {
        Some((bytes, mime)) => match HeaderValue::from_str(&mime) {
            Ok(mime) => ([(CONTENT_TYPE, mime)], bytes).into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        None if path == "deck.html" => (
            StatusCode::SERVICE_UNAVAILABLE,
            [(CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"))],
            NOT_BUILT,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn ws_upgrade(
    State(state): State<AppState>,
    ConnectInfo(conn): ConnectInfo<ConnInfo>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let origin = headers.get(ORIGIN).and_then(|o| o.to_str().ok());
    let public_host = state.settings.get().public_host;
    let Some(local) = conn.local else {
        return forbidden();
    };
    let ok = origin.is_some_and(|o| origin_allowed(o, &[local.ip()], public_host.as_deref(), state.port));
    if !ok {
        log::warn!("deck: refused WebSocket Origin {origin:?} from {}", conn.peer);
        return forbidden();
    }
    ws.max_message_size(MAX_WS_MESSAGE)
        .max_frame_size(MAX_WS_MESSAGE)
        .on_upgrade(move |socket| bridge(state, conn.peer, socket))
}

/// Pumps one WebSocket to and from its session until either side or the server stops.
async fn bridge(state: AppState, peer: SocketAddr, mut socket: WebSocket) {
    let mut shutdown = state.shutdown.clone();
    if *shutdown.borrow_and_update() {
        close(socket, "server stopping").await;
        return;
    }
    let SessionHandle {
        to_session,
        mut from_session,
    } = state.hub.connect(Transport::Remote { peer });
    let reason = loop {
        tokio::select! {
            _ = shutdown.changed() => break "server stopping",
            out = from_session.recv() => match out {
                Some(msg) => {
                    let text = match serde_json::to_string(&msg) {
                        Ok(text) => text,
                        Err(e) => {
                            log::error!("deck: cannot encode message: {e}");
                            continue;
                        }
                    };
                    // Never block on a client that stopped reading: stop and the
                    // send timeout still close the socket.
                    tokio::select! {
                        sent = tokio::time::timeout(SEND_TIMEOUT, socket.send(Message::Text(text.into()))) => {
                            match sent {
                                Ok(Ok(())) => {}
                                Ok(Err(_)) => return,
                                Err(_) => break "client too slow",
                            }
                        }
                        _ = shutdown.wait_for(|stopped| *stopped) => break "server stopping",
                    }
                }
                None => break "session ended",
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<ClientMsg>(&text) {
                    Ok(msg) => match to_session.try_send(msg) {
                        Ok(()) => {}
                        // The session is backed up only when the client floods it.
                        Err(mpsc::error::TrySendError::Full(_)) => break "too many messages",
                        Err(mpsc::error::TrySendError::Closed(_)) => break "session ended",
                    },
                    Err(e) => log::debug!("deck: ignoring malformed message from {peer}: {e}"),
                },
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
        }
    };
    close(socket, reason).await;
}

async fn close(mut socket: WebSocket, reason: &'static str) {
    let frame = CloseFrame {
        code: 1000,
        reason: reason.into(),
    };
    let _ = tokio::time::timeout(Duration::from_secs(1), socket.send(Message::Close(Some(frame)))).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_local_address_is_refused() {
        let peer: SocketAddr = "192.168.1.20:50000".parse().unwrap();
        let local: SocketAddr = "192.168.1.5:2943".parse().unwrap();
        let known = ConnInfo { peer, local: Some(local) };
        assert!(request_allowed(&known, Some("192.168.1.5:2943"), None));
        let unknown = ConnInfo { peer, local: None };
        assert!(!request_allowed(&unknown, Some("192.168.1.5:2943"), None));
        assert!(!request_allowed(&unknown, Some("0.0.0.0:2943"), None));
    }
}
