//! End-to-end tests: mock game → SDK client → hub → axum server → WebSocket client.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use sc_telemetry_client::stream::{self, ConnectionStatus, Dial, GameTask, Receivers};
use sc_telemetry_mock::{ListActions, MockServer};
use sc_telemetry_proto::v1::{
    ActorFrame, ActorLocomotionState, ActorState, ActorVitals, Gauge, TelemetryStreamResponse,
    TriggerableAction,
};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use super::layout::default_layout;
use super::pairing::new_device_token;
use super::server::{start, AssetSource, ServerHandle};
use super::session::{DeckHub, HubEvent};
use super::settings::{DeckSettings, DeckSettingsStore, PairedDevice};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const WAIT: Duration = Duration::from_secs(3);

struct MemAssets(HashMap<&'static str, (&'static str, &'static str)>);

impl AssetSource for MemAssets {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        self.0
            .get(path)
            .map(|(body, mime)| (body.as_bytes().to_vec(), (*mime).to_owned()))
    }
}

fn on_foot_frame() -> TelemetryStreamResponse {
    TelemetryStreamResponse {
        actor: Some(ActorFrame {
            state: Some(ActorState {
                locomotion: ActorLocomotionState::OnFoot as i32,
                ..ActorState::default()
            }),
            vitals: Some(ActorVitals {
                heart_rate: 72.0,
                health: Some(Gauge {
                    current: 80.0,
                    max: 100.0,
                }),
                ..ActorVitals::default()
            }),
            ..ActorFrame::default()
        }),
        ..TelemetryStreamResponse::default()
    }
}

fn act(name: &str, holdable: bool) -> TriggerableAction {
    TriggerableAction {
        action_name: name.to_owned(),
        category: "test".to_owned(),
        holdable,
    }
}

/// Mock game, SDK client, hub and server on an ephemeral port, plus one paired device.
struct Rig {
    mock: MockServer,
    _game: GameTask,
    _session: watch::Sender<Option<Receivers>>,
    _dir: tempfile::TempDir,
    store: Arc<DeckSettingsStore>,
    hub: DeckHub,
    server: Option<ServerHandle>,
    token: String,
    device_id: String,
}

impl Rig {
    async fn new() -> Self {
        let mock = MockServer::builder()
            .frames([on_foot_frame()])
            .interval(Duration::from_millis(50))
            .list_actions(ListActions::Ok(vec![act("a", false), act("h", true)]))
            .start()
            .await;
        let (senders, receivers) = stream::channels();
        let mut status = receivers.status.clone();
        let game = stream::spawn(
            Dial {
                addr: mock.addr().to_string(),
                passphrase: None,
                after_rejection: false,
                fast_until: None,
            },
            senders,
        );
        tokio::time::timeout(WAIT, status.wait_for(|s| *s == ConnectionStatus::Connected))
            .await
            .expect("mock game connects")
            .unwrap();

        let dir = tempfile::tempdir().unwrap();
        let (token, token_sha256) = new_device_token();
        let device_id = "dev-1".to_owned();
        let store = Arc::new(DeckSettingsStore::open(dir.path().join("deck.json")));
        store
            .update(|s| {
                *s = DeckSettings {
                    enabled: true,
                    actions_enabled: true,
                    port: 0,
                    devices: vec![PairedDevice {
                        id: device_id.clone(),
                        name: "Tablet".into(),
                        token_sha256,
                        paired_at: chrono::Utc::now(),
                        last_seen: None,
                    }],
                    ..DeckSettings::default()
                };
            })
            .unwrap();
        let (session, session_rx) = watch::channel(Some(receivers));
        let hub = DeckHub::new(session_rx, store.clone(), default_layout());
        let assets = MemAssets(HashMap::from([
            ("deck.html", ("<!doctype html><title>deck</title>", "text/html")),
            ("deck.js", ("console.log(1)", "text/javascript")),
        ]));
        let server = start(hub.clone(), store.clone(), Arc::new(assets)).await.unwrap();
        Self {
            mock,
            _game: game,
            _session: session,
            _dir: dir,
            store,
            hub,
            server: Some(server),
            token,
            device_id,
        }
    }

    fn port(&self) -> u16 {
        self.server.as_ref().unwrap().local_addr().port()
    }

    async fn ws(&self) -> Ws {
        let port = self.port();
        let mut request = format!("ws://127.0.0.1:{port}/ws").into_client_request().unwrap();
        request
            .headers_mut()
            .insert("origin", format!("http://127.0.0.1:{port}").parse().unwrap());
        let (ws, _) = tokio_tungstenite::connect_async(request).await.expect("ws connects");
        ws
    }

    /// A connection that authenticated with the rig's token and got its `hello`.
    async fn authed(&self) -> Ws {
        let mut ws = self.ws().await;
        send(&mut ws, json!({"type": "auth", "token": self.token})).await;
        let hello = recv_type(&mut ws, "hello").await;
        assert_eq!(hello["protocol"], 1);
        ws
    }

    /// Raw HTTP/1.1 GET with an exact `Host` header; returns the whole response text.
    async fn raw_get(&self, path: &str, host: &str) -> String {
        let mut tcp = TcpStream::connect(("127.0.0.1", self.port())).await.unwrap();
        let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        tcp.write_all(request.as_bytes()).await.unwrap();
        let mut out = String::new();
        tokio::time::timeout(WAIT, tcp.read_to_string(&mut out))
            .await
            .unwrap()
            .unwrap();
        out
    }
}

async fn send(ws: &mut Ws, msg: Value) {
    ws.send(Message::Text(msg.to_string().into())).await.unwrap();
}

/// The next JSON message; `None` when the socket closed.
async fn recv(ws: &mut Ws, wait: Duration) -> Option<Value> {
    loop {
        match tokio::time::timeout(wait, ws.next()).await {
            Err(_) => panic!("no message within {wait:?}"),
            Ok(Some(Ok(Message::Text(text)))) => return Some(serde_json::from_str(&text).unwrap()),
            Ok(Some(Ok(Message::Close(_)) | Err(_)) | None) => return None,
            Ok(Some(Ok(_))) => {}
        }
    }
}

/// Skips messages until one of type `kind` arrives.
async fn recv_type(ws: &mut Ws, kind: &str) -> Value {
    loop {
        let msg = recv(ws, WAIT).await.unwrap_or_else(|| panic!("closed before {kind}"));
        if msg["type"] == kind {
            return msg;
        }
    }
}

/// Asserts the socket closes (possibly after `allowed` messages) within `wait`.
async fn assert_closes(ws: &mut Ws, wait: Duration) {
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Err(_) => panic!("socket still open after {wait:?}"),
            Ok(Some(Ok(Message::Close(_)) | Err(_)) | None) => return,
            Ok(Some(Ok(_))) => {}
        }
    }
}

#[tokio::test]
async fn unauthenticated_socket_gets_nothing_but_auth_failed() {
    let rig = Rig::new().await;
    let mut ws = rig.ws().await;
    // nothing arrives unasked, although the game streams frames
    assert!(tokio::time::timeout(Duration::from_millis(400), ws.next()).await.is_err());
    send(&mut ws, json!({"type": "press", "press_id": "p1", "action": "a"})).await;
    assert_eq!(
        recv(&mut ws, WAIT).await,
        Some(json!({"type": "auth_failed", "reason": "unauthenticated"}))
    );
    assert_closes(&mut ws, WAIT).await;
    // a wrong token fails too
    let mut ws = rig.ws().await;
    send(&mut ws, json!({"type": "auth", "token": "nope"})).await;
    assert_eq!(
        recv(&mut ws, WAIT).await,
        Some(json!({"type": "auth_failed", "reason": "invalid_token"}))
    );
    assert_closes(&mut ws, WAIT).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(rig.mock.counters().trigger_calls.is_empty());
}

#[tokio::test]
async fn pairing_with_code_returns_token_then_auth_works() {
    let rig = Rig::new().await;
    let mut ws = rig.ws().await;
    send(&mut ws, json!({"type": "pair", "secret_or_code": "ABCDEF", "device_name": "x"})).await;
    assert_eq!(
        recv(&mut ws, WAIT).await,
        Some(json!({"type": "auth_failed", "reason": "no_pairing"}))
    );
    let offer = rig.hub.start_pairing();
    // wrong code: the socket stays open for another try
    send(&mut ws, json!({"type": "pair", "secret_or_code": "WRONG2", "device_name": "x"})).await;
    assert_eq!(
        recv(&mut ws, WAIT).await,
        Some(json!({"type": "auth_failed", "reason": "invalid_code"}))
    );
    let code = offer.code.to_lowercase();
    send(&mut ws, json!({"type": "pair", "secret_or_code": code, "device_name": " Pixel Tab "})).await;
    let paired = recv(&mut ws, WAIT).await.unwrap();
    assert_eq!(paired["type"], "paired");
    let token = paired["token"].as_str().unwrap().to_owned();
    let device_id = paired["device_id"].as_str().unwrap().to_owned();
    assert_eq!(recv(&mut ws, WAIT).await.unwrap()["type"], "hello");

    let stored = rig.store.get();
    let device = stored.devices.iter().find(|d| d.id == device_id).expect("device stored");
    assert_eq!(device.name, "Pixel Tab");
    assert_ne!(device.token_sha256, token, "only the hash is stored");

    // the offer is single use
    let mut other = rig.ws().await;
    send(&mut other, json!({"type": "pair", "secret_or_code": offer.code, "device_name": "y"})).await;
    assert_eq!(
        recv(&mut other, WAIT).await,
        Some(json!({"type": "auth_failed", "reason": "no_pairing"}))
    );

    // the new token authenticates a fresh connection
    let mut again = rig.ws().await;
    send(&mut again, json!({"type": "auth", "token": token})).await;
    assert_eq!(recv(&mut again, WAIT).await.unwrap()["type"], "hello");
}

#[tokio::test]
async fn hello_then_fields_and_context_arrive() {
    let rig = Rig::new().await;
    let mut ws = rig.ws().await;
    send(&mut ws, json!({"type": "auth", "token": rig.token})).await;
    let hello = recv(&mut ws, WAIT).await.unwrap();
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["actions_enabled"], true);
    assert_eq!(hello["layout"]["pages"].as_array().unwrap().len(), 7);
    assert!(hello["fields"].as_array().unwrap().iter().any(|f| f["id"] == "heart_rate"));
    // the allowlist may still be on its way; a newer hello then follows
    let mut hello = hello;
    while hello["actions"].as_array().unwrap().is_empty() {
        hello = recv_type(&mut ws, "hello").await;
    }
    let actions = hello["actions"].as_array().unwrap();
    assert!(actions.iter().any(|a| a["name"] == "h" && a["holdable"] == true));

    let mut heart = None;
    let mut page = None;
    while heart.is_none() || page.is_none() {
        let msg = recv(&mut ws, WAIT).await.expect("open");
        match msg["type"].as_str().unwrap() {
            "fields" => {
                if let Some(v) = msg["values"].get("heart_rate") {
                    heart = Some(v.clone());
                }
            }
            "context" if msg["page"].is_string() => {
                assert_eq!(msg["context"]["regime"], "on_foot");
                assert_eq!(msg["context"]["dead"], false);
                page = Some(msg["page"].clone());
            }
            _ => {}
        }
    }
    assert_eq!(page.unwrap(), "SELF");
    assert_eq!(heart.unwrap()["value"].as_f64(), Some(72.0));
}

#[tokio::test]
async fn press_reaches_mock_once_and_result_returns() {
    let rig = Rig::new().await;
    let mut ws = rig.authed().await;
    send(&mut ws, json!({"type": "press", "press_id": "p1", "action": "a"})).await;
    let result = recv_type(&mut ws, "action_result").await;
    assert_eq!(result, json!({"type": "action_result", "press_id": "p1", "status": "ok"}));
    assert_eq!(rig.mock.wait_for_trigger_calls(1, WAIT).await, vec!["a"]);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(rig.mock.counters().trigger_calls.len(), 1);
}

#[tokio::test]
async fn presses_are_refused_while_actions_are_disabled() {
    let rig = Rig::new().await;
    rig.store.update(|s| s.actions_enabled = false).unwrap();
    let mut ws = rig.authed().await;
    send(&mut ws, json!({"type": "press", "press_id": "p1", "action": "a"})).await;
    let result = recv_type(&mut ws, "action_result").await;
    assert_eq!(result["status"], "actions_disabled");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(rig.mock.counters().trigger_calls.is_empty());
}

#[tokio::test]
async fn reconnect_resend_same_press_id_is_duplicate() {
    let rig = Rig::new().await;
    let mut first = rig.authed().await;
    send(&mut first, json!({"type": "press", "press_id": "p1", "action": "a"})).await;
    assert_eq!(recv_type(&mut first, "action_result").await["status"], "ok");
    // Wi-Fi drops: the socket dies without a close handshake
    drop(first);

    let mut second = rig.authed().await;
    send(&mut second, json!({"type": "press", "press_id": "p1", "action": "a"})).await;
    assert_eq!(recv_type(&mut second, "action_result").await["status"], "duplicate");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(rig.mock.counters().trigger_calls, vec!["a"]);
}

#[tokio::test]
async fn revoked_device_socket_closes_within_1s() {
    let rig = Rig::new().await;
    let mut ws = rig.authed().await;
    assert_eq!(rig.hub.revoke_device(&rig.device_id), Ok(true));
    let started = std::time::Instant::now();
    assert_eq!(recv_type(&mut ws, "revoked").await, json!({"type": "revoked"}));
    assert_closes(&mut ws, Duration::from_secs(1)).await;
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
    assert!(rig.store.get().devices.is_empty());

    let mut again = rig.ws().await;
    send(&mut again, json!({"type": "auth", "token": rig.token})).await;
    assert_eq!(
        recv(&mut again, WAIT).await,
        Some(json!({"type": "auth_failed", "reason": "invalid_token"}))
    );
}

#[tokio::test]
async fn revoke_all_closes_live_sockets_and_forgets_devices() {
    let rig = Rig::new().await;
    let mut ws = rig.authed().await;
    assert_eq!(rig.hub.revoke_all_devices(), Ok(()));
    assert_eq!(recv_type(&mut ws, "revoked").await, json!({"type": "revoked"}));
    assert_closes(&mut ws, Duration::from_secs(1)).await;
    assert!(rig.store.get().devices.is_empty());
    assert_eq!(rig.hub.revoke_all_devices(), Ok(()), "no devices left is fine");
}

/// Queues presses behind a held gateway turn, ends the session with `end`, then
/// releases the gateway: nothing may reach the game.
async fn queued_presses_after(end: impl AsyncFnOnce(&Rig, Ws)) {
    let rig = Rig::new().await;
    let mut ws = rig.authed().await;
    let gateway = rig.hub.gateway();
    let turn = gateway.hold_turn().await;
    for i in 0..5 {
        send(&mut ws, json!({"type": "press", "press_id": format!("p{i}"), "action": "a"})).await;
    }
    // let the worker take p0 to the gate and queue the rest
    tokio::time::sleep(Duration::from_millis(200)).await;
    end(&rig, ws).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(turn);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(rig.mock.counters().trigger_calls.is_empty(), "{:?}", rig.mock.counters().trigger_calls);
}

#[tokio::test]
async fn press_queued_too_long_expires_unsent() {
    let rig = Rig::new().await;
    let mut ws = rig.authed().await;
    let gateway = rig.hub.gateway();
    let turn = gateway.hold_turn().await;
    send(&mut ws, json!({"type": "press", "press_id": "late", "action": "a"})).await;
    // a stalled game call ahead of it: the press waits past the limit
    tokio::time::sleep(super::session::PRESS_MAX_AGE + Duration::from_millis(300)).await;
    drop(turn);
    assert_eq!(
        recv_type(&mut ws, "action_result").await,
        json!({"type": "action_result", "press_id": "late", "status": "expired"})
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(rig.mock.counters().trigger_calls.is_empty(), "{:?}", rig.mock.counters().trigger_calls);

    // a fresh press goes through as usual
    send(&mut ws, json!({"type": "press", "press_id": "now", "action": "a"})).await;
    assert_eq!(
        recv_type(&mut ws, "action_result").await,
        json!({"type": "action_result", "press_id": "now", "status": "ok"})
    );
}

#[tokio::test]
async fn actions_switched_off_while_queued_are_not_sent() {
    let rig = Rig::new().await;
    let mut ws = rig.authed().await;
    let gateway = rig.hub.gateway();
    let turn = gateway.hold_turn().await;
    send(&mut ws, json!({"type": "press", "press_id": "p", "action": "a"})).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    rig.store.update(|s| s.actions_enabled = false).unwrap();
    drop(turn);
    assert_eq!(
        recv_type(&mut ws, "action_result").await,
        json!({"type": "action_result", "press_id": "p", "status": "actions_disabled"})
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(rig.mock.counters().trigger_calls.is_empty());
}

#[tokio::test]
async fn revoked_device_queued_presses_are_not_sent() {
    queued_presses_after(async |rig: &Rig, mut ws: Ws| {
        assert_eq!(rig.hub.revoke_device(&rig.device_id), Ok(true));
        assert_eq!(recv_type(&mut ws, "revoked").await, json!({"type": "revoked"}));
        assert_closes(&mut ws, Duration::from_secs(1)).await;
    })
    .await;
}

#[tokio::test]
async fn disconnect_drops_queued_presses() {
    queued_presses_after(async |_rig: &Rig, ws: Ws| drop(ws)).await;
}

#[tokio::test]
async fn stop_closes_live_sockets() {
    let mut rig = Rig::new().await;
    let port = rig.port();
    let mut authed = rig.authed().await;
    let mut pending = rig.ws().await; // not authenticated yet
    let started = std::time::Instant::now();
    rig.server.take().unwrap().stop().await;
    assert_closes(&mut authed, Duration::from_secs(1)).await;
    assert_closes(&mut pending, Duration::from_secs(1)).await;
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err(), "listener closed");
}

#[tokio::test]
async fn port_in_use_returns_error() {
    let rig = Rig::new().await;
    let taken = rig.port();
    rig.store.update(|s| s.port = taken).unwrap();
    let assets = Arc::new(MemAssets(HashMap::new()));
    let err = start(rig.hub.clone(), rig.store.clone(), assets).await.err().expect("bind fails");
    assert!(err.contains(&taken.to_string()), "{err}");
    assert!(err.contains("in use"), "{err}");
}

#[tokio::test]
async fn foreign_host_header_gets_403() {
    let rig = Rig::new().await;
    let port = rig.port();
    let evil = rig.raw_get("/", &format!("evil.example:{port}")).await;
    assert!(evil.starts_with("HTTP/1.1 403"), "{evil}");
    let evil_ws = rig.raw_get("/ws", "evil.example").await;
    assert!(evil_ws.starts_with("HTTP/1.1 403"), "{evil_ws}");

    let ok = rig.raw_get("/", &format!("127.0.0.1:{port}")).await;
    assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
    let lower = ok.to_ascii_lowercase();
    assert!(lower.contains("cache-control: no-store"), "{ok}");
    assert!(lower.contains("connect-src 'self' ws: wss:"), "{ok}");
    assert!(ok.contains("<title>deck</title>"));
    let js = rig.raw_get("/deck.js", &format!("localhost:{port}")).await;
    assert!(js.starts_with("HTTP/1.1 200") && !js.to_ascii_lowercase().contains("no-store"), "{js}");
    let traversal = rig.raw_get("/../Cargo.toml", &format!("localhost:{port}")).await;
    assert!(!traversal.starts_with("HTTP/1.1 200"), "{traversal}");

    // a WebSocket from a foreign Origin is refused before the upgrade
    let mut request = format!("ws://127.0.0.1:{port}/ws").into_client_request().unwrap();
    request.headers_mut().insert("origin", "http://evil.example".parse().unwrap());
    match tokio_tungstenite::connect_async(request).await {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            assert_eq!(response.status(), 403);
        }
        other => panic!("expected 403, got {:?}", other.map(|_| ())),
    }
    // and so is one without any Origin
    let request = format!("ws://127.0.0.1:{port}/ws").into_client_request().unwrap();
    assert!(tokio_tungstenite::connect_async(request).await.is_err());
}

#[tokio::test]
async fn missing_deck_html_gives_503_hint() {
    let rig = Rig::new().await;
    let assets = Arc::new(MemAssets(HashMap::new()));
    let server = start(rig.hub.clone(), rig.store.clone(), assets).await.unwrap();
    let port = server.local_addr().port();
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = format!("GET / HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n");
    tcp.write_all(request.as_bytes()).await.unwrap();
    let mut out = String::new();
    tcp.read_to_string(&mut out).await.unwrap();
    assert!(out.starts_with("HTTP/1.1 503"), "{out}");
    assert!(out.contains("npm run build"), "{out}");
    server.stop().await;
}

/// The built frontend as files, typed the way Tauri's asset resolver types them.
struct DirAssets(std::path::PathBuf);

impl AssetSource for DirAssets {
    fn get(&self, path: &str) -> Option<(Vec<u8>, String)> {
        let bytes = std::fs::read(self.0.join(path)).ok()?;
        let mime = tauri::utils::mime_type::MimeType::parse(&bytes, path);
        Some((bytes, mime))
    }
}

/// Raw GET against `port`; returns (head, body bytes).
async fn get_bytes(port: u16, path: &str) -> (String, Vec<u8>) {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    tcp.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    tokio::time::timeout(WAIT, tcp.read_to_end(&mut out)).await.unwrap().unwrap();
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").expect("header end") + 4;
    (String::from_utf8_lossy(&out[..split]).to_lowercase(), out[split..].to_vec())
}

#[tokio::test]
async fn serves_built_deck_files_from_a_dist_dir() {
    let rig = Rig::new().await;
    let dist = tempfile::tempdir().unwrap();
    let wake = include_bytes!("../../../src/public/deck-wake.mp4");
    std::fs::create_dir(dist.path().join("assets")).unwrap();
    for (path, bytes) in [
        ("deck.html", &b"<!doctype html><script type=module src=/assets/app-x1.js></script>"[..]),
        ("assets/app-x1.js", b"export{}"),
        ("assets/app-x1.css", b"body{}"),
        ("deck-manifest.json", b"{\"name\":\"deck\"}"),
        ("deck-wake.mp4", &wake[..]),
    ] {
        std::fs::write(dist.path().join(path), bytes).unwrap();
    }
    let assets = Arc::new(DirAssets(dist.path().to_owned()));
    let server = start(rig.hub.clone(), rig.store.clone(), assets).await.unwrap();
    let port = server.local_addr().port();

    let (head, body) = get_bytes(port, "/").await;
    assert!(head.starts_with("http/1.1 200"), "{head}");
    assert!(head.contains("content-type: text/html"), "{head}");
    assert!(head.contains("content-security-policy: default-src 'self'"), "{head}");
    assert!(body.starts_with(b"<!doctype html>"));
    for (path, mime) in [
        ("/assets/app-x1.js", "text/javascript"),
        ("/assets/app-x1.css", "text/css"),
        // Not `.webmanifest`: Tauri would type that as text/html.
        ("/deck-manifest.json", "application/json"),
        // Same-origin media: the CSP's default-src 'self' covers it (data: would not).
        ("/deck-wake.mp4", "video/mp4"),
    ] {
        let (head, body) = get_bytes(port, path).await;
        assert!(head.starts_with("http/1.1 200"), "{path}: {head}");
        assert!(head.contains(&format!("content-type: {mime}")), "{path}: {head}");
        assert!(!body.is_empty(), "{path}");
    }
    let (head, _) = get_bytes(port, "/assets/missing.js").await;
    assert!(head.starts_with("http/1.1 404"), "{head}");
    server.stop().await;
}

#[tokio::test]
async fn health_echoes_nonce() {
    let rig = Rig::new().await;
    let port = rig.port();
    let out = rig.raw_get("/deck-health?nonce=abc123", &format!("127.0.0.1:{port}")).await;
    assert!(out.starts_with("HTTP/1.1 200"), "{out}");
    let body = out.split("\r\n\r\n").nth(1).unwrap();
    let body: Value = serde_json::from_str(body).unwrap();
    assert_eq!(body, json!({"app": "penguin-citizen", "nonce": "abc123"}));
}

async fn next_event(rx: &mut tokio::sync::broadcast::Receiver<HubEvent>) -> HubEvent {
    tokio::time::timeout(WAIT, rx.recv()).await.expect("hub event").unwrap()
}

#[tokio::test]
async fn hub_reports_pairing_presence_rename_and_removal() {
    let rig = Rig::new().await;
    let mut events = rig.hub.events();

    // an existing device comes online, then goes offline when its socket drops
    let mut ws = rig.ws().await;
    send(&mut ws, json!({"type": "auth", "token": rig.token})).await;
    assert_eq!(recv(&mut ws, WAIT).await.unwrap()["type"], "hello");
    assert_eq!(next_event(&mut events).await, HubEvent::DevicesChanged);
    assert_eq!(rig.hub.online_devices(), vec![rig.device_id.clone()]);
    drop(ws);
    assert_eq!(next_event(&mut events).await, HubEvent::DevicesChanged);
    assert!(rig.hub.online_devices().is_empty());

    // pairing announces the new device by name
    let offer = rig.hub.start_pairing();
    let mut ws = rig.ws().await;
    send(&mut ws, json!({"type": "pair", "secret_or_code": offer.code, "device_name": "Pad"})).await;
    let device_id = recv(&mut ws, WAIT).await.unwrap()["device_id"].as_str().unwrap().to_owned();
    assert_eq!(
        next_event(&mut events).await,
        HubEvent::Paired {
            device_id: device_id.clone(),
            name: "Pad".into()
        }
    );
    assert_eq!(next_event(&mut events).await, HubEvent::DevicesChanged); // list
    assert_eq!(next_event(&mut events).await, HubEvent::DevicesChanged); // online

    // rename is sanitised and persisted
    assert_eq!(rig.hub.rename_device(&device_id, "  Wand\u{7}tablet "), Ok(true));
    assert_eq!(next_event(&mut events).await, HubEvent::DevicesChanged);
    let stored = rig.store.get();
    assert_eq!(stored.devices.iter().find(|d| d.id == device_id).unwrap().name, "Wandtablet");
    assert_eq!(rig.hub.rename_device("nope", "x"), Ok(false));

    // removal: list change, then offline as the socket closes
    assert_eq!(rig.hub.revoke_device(&device_id), Ok(true));
    assert_eq!(next_event(&mut events).await, HubEvent::DevicesChanged);
    assert_eq!(next_event(&mut events).await, HubEvent::DevicesChanged);
    assert!(rig.hub.online_devices().is_empty());
}

#[tokio::test]
async fn hub_reports_pairing_lock() {
    let rig = Rig::new().await;
    let mut events = rig.hub.events();
    rig.hub.start_pairing();
    let mut ws = rig.ws().await;
    for attempt in 1..=5 {
        send(&mut ws, json!({"type": "pair", "secret_or_code": "WRONG2", "device_name": "x"})).await;
        let reason = if attempt < 5 { "invalid_code" } else { "locked" };
        assert_eq!(
            recv(&mut ws, WAIT).await,
            Some(json!({"type": "auth_failed", "reason": reason}))
        );
    }
    // the settings card learns about the lock so it can offer a new code
    assert_eq!(next_event(&mut events).await, HubEvent::PairingLocked);
    // further attempts are refused, but the lock is announced only once
    send(&mut ws, json!({"type": "pair", "secret_or_code": "WRONG2", "device_name": "x"})).await;
    assert_eq!(
        recv(&mut ws, WAIT).await,
        Some(json!({"type": "auth_failed", "reason": "locked"}))
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        matches!(events.try_recv(), Err(tokio::sync::broadcast::error::TryRecvError::Empty)),
        "no second PairingLocked"
    );
}
