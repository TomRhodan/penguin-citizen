//! Network helpers for the deck settings: LAN addresses, the deck URL and its
//! QR code, host/port validation, the local firewall, and the reverse-proxy check.

use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use serde::Serialize;

use super::settings::DeckSettings;

/// An address of this PC that a tablet can open the deck on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LanAddr {
    pub ip: IpAddr,
    pub iface: String,
    /// The interface carries the default route (the "real" LAN card).
    pub default_route: bool,
}

/// Interface name prefixes of loopback and container/VM/overlay networks; never offered
/// (a tablet cannot reach them, and the peer check refuses CGNAT/overlay ranges anyway).
const EXCLUDED_IFACES: [&str; 12] = [
    "docker", "br-", "veth", "virbr", "lo", "vboxnet", "vmnet", "lxdbr", "podman", "cni", "flannel", "tailscale",
];

fn excluded(iface: &str) -> bool {
    EXCLUDED_IFACES.iter().any(|p| iface.starts_with(p))
}

/// Ranks raw `(iface, ip)` pairs: IPv4 only (the server listens on IPv4), no
/// loopback/bridges; private addresses first, the default-route interface first
/// among them, then by interface name and address for a stable order.
pub fn rank_addresses(raw: Vec<(String, IpAddr)>, default_iface: Option<&str>) -> Vec<LanAddr> {
    let mut list: Vec<LanAddr> = raw
        .into_iter()
        .filter(|(iface, ip)| {
            !excluded(iface)
                && matches!(ip, IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified()
                    && !v4.is_link_local() && !v4.is_multicast())
        })
        .map(|(iface, ip)| LanAddr {
            default_route: default_iface == Some(iface.as_str()),
            iface,
            ip,
        })
        .collect();
    let private = |a: &LanAddr| matches!(a.ip, IpAddr::V4(v4) if v4.is_private());
    list.sort_by(|a, b| {
        private(b)
            .cmp(&private(a))
            .then(b.default_route.cmp(&a.default_route))
            .then_with(|| a.iface.cmp(&b.iface))
            .then(a.ip.cmp(&b.ip))
    });
    list.dedup();
    list
}

/// The interface of the default route from `/proc/net/route` text
/// (destination and mask 0; the lowest metric wins).
pub fn default_route_iface(proc_net_route: &str) -> Option<String> {
    proc_net_route
        .lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&str> = line.split_whitespace().collect();
            let (iface, dest, metric, mask) = (cols.first()?, cols.get(1)?, cols.get(6)?, cols.get(7)?);
            let zero = |hex: &str| u32::from_str_radix(hex, 16).ok() == Some(0);
            (zero(dest) && zero(mask)).then(|| (metric.parse::<u32>().unwrap_or(u32::MAX), (*iface).to_owned()))
        })
        .min()
        .map(|(_, iface)| iface)
}

/// This PC's LAN addresses, best first.
pub fn lan_addresses() -> Vec<LanAddr> {
    let raw = match if_addrs::get_if_addrs() {
        Ok(list) => list.into_iter().map(|i| (i.name.clone(), i.ip())).collect(),
        Err(e) => {
            log::warn!("deck: cannot list network interfaces: {e}");
            Vec::new()
        }
    };
    let route = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    rank_addresses(raw, default_route_iface(&route).as_deref())
}

/// The QR code of `url` as an inline SVG document.
pub fn qr_svg(url: &str) -> String {
    use qrcode::render::svg;
    match qrcode::QrCode::new(url.as_bytes()) {
        Ok(code) => code
            .render::<svg::Color>()
            .min_dimensions(240, 240)
            .dark_color(svg::Color("#000000"))
            .light_color(svg::Color("#ffffff"))
            .build(),
        Err(e) => {
            log::error!("deck: cannot encode QR code: {e}");
            String::new()
        }
    }
}

/// The address the deck is opened on: `https://<public_host>/` when a reverse
/// proxy host is set, else `http://<ip>:<port>/`.
pub fn deck_url(settings: &DeckSettings, chosen_ip: IpAddr) -> String {
    match settings.public_host.as_deref() {
        Some(host) if !host.is_empty() => format!("https://{host}/"),
        _ => lan_url(chosen_ip, settings.port),
    }
}

/// The plain LAN address `http://<ip>:<port>/` (always works, also next to a proxy host).
pub fn lan_url(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V4(v4) => format!("http://{v4}:{port}/"),
        IpAddr::V6(v6) => format!("http://[{v6}]:{port}/"),
    }
}

/// Fallback when no LAN address is found (only the PC itself can connect).
pub const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// Ports below 1024 need root; 0 would bind a random port.
pub fn valid_port(port: u16) -> bool {
    port >= 1024
}

/// Why a public host was refused (stable codes the UI translates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostError {
    /// Not a hostname (spaces, path, bad port, bad label, ...): `invalid_host`.
    Invalid,
    /// An IP literal: use the plain LAN address instead (`host_is_ip`).
    IsIp,
}

impl HostError {
    pub fn code(self) -> &'static str {
        match self {
            HostError::Invalid => "invalid_host",
            HostError::IsIp => "host_is_ip",
        }
    }
}

/// Normalises a reverse-proxy host: strips `http(s)://` and a trailing `/`,
/// lowercases, allows an optional numeric `:port`. Returns `host[:port]`.
pub fn normalize_public_host(input: &str) -> Result<String, HostError> {
    let mut s = input.trim().to_ascii_lowercase();
    for scheme in ["https://", "http://"] {
        if let Some(rest) = s.strip_prefix(scheme) {
            s = rest.to_owned();
            break;
        }
    }
    let s = s.strip_suffix('/').unwrap_or(&s);
    let bare = s.trim_start_matches('[').trim_end_matches(']');
    if bare.parse::<IpAddr>().is_ok() {
        return Err(HostError::IsIp);
    }
    let (host, port) = match s.rsplit_once(':') {
        Some((h, p)) => {
            let port_ok = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n > 0);
            if !port_ok {
                return Err(HostError::Invalid);
            }
            (h, Some(p))
        }
        None => (s, None),
    };
    let host_bare = host.trim_start_matches('[').trim_end_matches(']');
    if host_bare.parse::<IpAddr>().is_ok() {
        return Err(HostError::IsIp);
    }
    let label_ok = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if host.is_empty() || host.len() > 253 || !host.split('.').all(label_ok) {
        return Err(HostError::Invalid);
    }
    Ok(match port {
        Some(p) => format!("{host}:{p}"),
        None => host.to_owned(),
    })
}

// ---------------------------------------------------------------------------
// Firewall

/// Whether the local firewall lets tablets reach the deck port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum FirewallStatus {
    /// No supported firewall (ufw, firewalld) found.
    None,
    /// The firewall is off, or the port is allowed.
    OpenOrInactive,
    /// The firewall is on and the port is not allowed.
    Blocked { tool: String, fix_command: String },
    /// The firewall is on, but its rules cannot be read (e.g. ufw rule files that only
    /// root may read): no warning, a neutral hint with the command instead.
    Unknown { tool: String, fix_command: String },
}

/// ufw's verdict from its files, as read: `conf` (`/etc/ufw/ufw.conf`), `defaults`
/// (`/etc/default/ufw`) and the rule files. A missing file counts as empty; any other
/// read error makes the answer `Unknown` unless a readable file already allows the port.
pub fn ufw_verdict(
    port: u16,
    conf: &std::io::Result<String>,
    defaults: &std::io::Result<String>,
    rules: &[std::io::Result<String>],
) -> FirewallStatus {
    use std::io::ErrorKind::NotFound;
    let unreadable = |r: &std::io::Result<String>| matches!(r, Err(e) if e.kind() != NotFound);
    let text = |r: &std::io::Result<String>| r.as_ref().map(String::as_str).unwrap_or("").to_owned();
    let unknown = || FirewallStatus::Unknown {
        tool: "ufw".into(),
        fix_command: ufw_fix(port),
    };
    if unreadable(conf) {
        return unknown();
    }
    if !ufw_conf_enabled(&text(conf)) || ufw_default_accepts(&text(defaults)) {
        return FirewallStatus::OpenOrInactive;
    }
    if rules.iter().any(|r| ufw_rules_allow(&text(r), port)) {
        return FirewallStatus::OpenOrInactive;
    }
    if unreadable(defaults) || rules.iter().any(unreadable) {
        return unknown();
    }
    FirewallStatus::Blocked {
        tool: "ufw".into(),
        fix_command: ufw_fix(port),
    }
}

async fn read_logged(path: &str) -> std::io::Result<String> {
    let result = tokio::fs::read_to_string(path).await;
    if let Err(e) = &result {
        if e.kind() != std::io::ErrorKind::NotFound {
            log::warn!("deck: cannot read {path}: {e}");
        }
    }
    result
}

/// What `/etc/ufw/user.rules` (or `user6.rules`) says about `port`/tcp.
pub fn ufw_rules_allow(user_rules: &str, port: u16) -> bool {
    // `### tuple ### <action> <proto> <dport> <dst> <sport> <src> <direction> [comment=..]`
    user_rules.lines().any(|line| {
        let Some(tuple) = line.trim().strip_prefix("### tuple ###") else {
            return false;
        };
        let cols: Vec<&str> = tuple.split_whitespace().collect();
        let (Some(action), Some(proto), Some(dport)) = (cols.first(), cols.get(1), cols.get(2)) else {
            return false;
        };
        let incoming = cols.get(6).is_none_or(|d| *d == "in");
        matches!(*action, "allow" | "limit")
            && matches!(*proto, "tcp" | "any")
            && incoming
            && port_list_contains(dport, port, ':')
    })
}

/// `2943`, `3000:3100` (or with `-`), comma lists, `any`.
fn port_list_contains(spec: &str, port: u16, range_sep: char) -> bool {
    spec.split(',').any(|part| {
        if part == "any" {
            return true;
        }
        match part.split_once(range_sep) {
            Some((lo, hi)) => matches!((lo.parse::<u16>(), hi.parse::<u16>()), (Ok(lo), Ok(hi)) if (lo..=hi).contains(&port)),
            None => part.parse::<u16>() == Ok(port),
        }
    })
}

/// Whether `/etc/ufw/ufw.conf` has `ENABLED=yes`.
pub fn ufw_conf_enabled(ufw_conf: &str) -> bool {
    ufw_conf.lines().any(|line| {
        line.trim()
            .strip_prefix("ENABLED=")
            .is_some_and(|v| v.trim().trim_matches(['"', '\'']).eq_ignore_ascii_case("yes"))
    })
}

/// Whether `/etc/default/ufw` lets incoming traffic through by default
/// (`DEFAULT_INPUT_POLICY="ACCEPT"`).
pub fn ufw_default_accepts(default_ufw: &str) -> bool {
    default_ufw.lines().any(|line| {
        line.trim()
            .strip_prefix("DEFAULT_INPUT_POLICY=")
            .is_some_and(|v| v.trim().trim_matches(['"', '\'']).eq_ignore_ascii_case("ACCEPT"))
    })
}

/// Whether `firewall-cmd --list-ports` output (`2943/tcp 3000-3100/udp ...`) opens `port`/tcp.
pub fn firewalld_ports_allow(list_ports: &str, port: u16) -> bool {
    list_ports.split_whitespace().any(|entry| {
        entry
            .strip_suffix("/tcp")
            .is_some_and(|spec| port_list_contains(spec, port, '-'))
    })
}

fn ufw_fix(port: u16) -> String {
    format!("ufw allow {port}/tcp comment 'Penguin Citizen deck'")
}

fn firewalld_fix(port: u16) -> String {
    format!("firewall-cmd --permanent --add-port={port}/tcp && firewall-cmd --reload")
}

async fn command_output(program: &str, args: &[&str]) -> Option<(bool, String)> {
    let out = tokio::process::Command::new(program).args(args).output().await.ok()?;
    Some((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned()))
}

fn program_exists(program: &str) -> bool {
    ["/usr/bin", "/usr/sbin", "/bin", "/sbin"]
        .iter()
        .any(|dir| std::path::Path::new(dir).join(program).exists())
}

/// Checks firewalld first (when running), then ufw. Never needs root: ufw's
/// state comes from its world-readable config files, not `ufw status`.
pub async fn firewall_status(port: u16) -> FirewallStatus {
    if program_exists("firewall-cmd") {
        if let Some((_, state)) = command_output("firewall-cmd", &["--state"]).await {
            if state.trim() == "running" {
                return match command_output("firewall-cmd", &["--list-ports"]).await {
                    Some((true, ports)) if firewalld_ports_allow(&ports, port) => FirewallStatus::OpenOrInactive,
                    // Not allowed, or not queryable: offer the (idempotent) fix.
                    _ => FirewallStatus::Blocked {
                        tool: "firewalld".into(),
                        fix_command: firewalld_fix(port),
                    },
                };
            }
        }
    }
    if program_exists("ufw") {
        let conf = read_logged("/etc/ufw/ufw.conf").await;
        let defaults = read_logged("/etc/default/ufw").await;
        let rules = [
            read_logged("/etc/ufw/user.rules").await,
            read_logged("/etc/ufw/user6.rules").await,
        ];
        return ufw_verdict(port, &conf, &defaults, &rules);
    }
    FirewallStatus::None
}

/// Opens `port`/tcp in the active firewall via pkexec (graphical password prompt).
pub async fn open_firewall(port: u16) -> Result<crate::system_check::FixResult, String> {
    let script = match firewall_status(port).await {
        FirewallStatus::Blocked { fix_command, .. } => fix_command,
        _ => return Ok(crate::system_check::FixResult::ok("Firewall already allows the deck port")),
    };
    let hint = format!("pkexec not found. Run manually: sudo sh -c \"{script}\"");
    tokio::task::spawn_blocking(move || {
        crate::system_check::run_pkexec_fix(&script, &hint, "Deck port opened in the firewall")
    })
    .await
    .map_err(|e| format!("Task failed: {e}"))
}

// ---------------------------------------------------------------------------
// Reverse-proxy check

/// Result of "Verbindung testen" against the user's reverse proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyCheck {
    Ok,
    /// The host name does not resolve.
    Dns,
    /// TLS failed (invalid, expired or self-signed certificate, wrong name).
    Certificate,
    /// No connection, timeout, or the proxy answered with an error.
    Unreachable,
    /// Something answered, but not this app (nonce mismatch, redirect, other page).
    WrongTarget,
    /// `/deck-health` works, but the WebSocket upgrade does not (NPM: "Websockets Support").
    WebSocketBlocked,
}

const PROXY_TIMEOUT: Duration = Duration::from_secs(8);

pub fn health_url(public_host: &str, nonce: &str) -> String {
    format!("https://{public_host}/deck-health?nonce={nonce}")
}

/// The `wss://<host>/ws` endpoint, written as `https://` (reqwest speaks HTTP; the
/// upgrade headers make it a WebSocket handshake).
pub fn ws_url(public_host: &str) -> String {
    format!("https://{public_host}/ws")
}

/// What a failed request means, from the error's `source()` chain texts.
pub fn classify_request_error(chain: &[String], is_timeout: bool) -> ProxyCheck {
    if is_timeout {
        return ProxyCheck::Unreachable;
    }
    let tls = chain.iter().any(|m| {
        let m = m.to_ascii_lowercase();
        ["certificate", "ssl", "tls", "handshake"].iter().any(|k| m.contains(k))
    });
    if tls {
        ProxyCheck::Certificate
    } else {
        ProxyCheck::Unreachable
    }
}

/// The health answer must be ours and carry our nonce.
pub fn health_result(status: u16, body: &str, nonce: &str) -> ProxyCheck {
    match status {
        200 => {
            let ours = serde_json::from_str::<serde_json::Value>(body).is_ok_and(|v| {
                v["app"] == "penguin-citizen" && v["nonce"].as_str() == Some(nonce)
            });
            if ours {
                ProxyCheck::Ok
            } else {
                ProxyCheck::WrongTarget
            }
        }
        // The proxy itself cannot reach this PC (wrong forward IP/port, server off).
        502..=504 => ProxyCheck::Unreachable,
        _ => ProxyCheck::WrongTarget,
    }
}

/// The WebSocket probe only needs `101 Switching Protocols`.
pub fn upgrade_result(status: u16) -> ProxyCheck {
    if status == 101 {
        ProxyCheck::Ok
    } else {
        ProxyCheck::WebSocketBlocked
    }
}

fn error_chain(e: &reqwest::Error) -> Vec<String> {
    let mut chain = Vec::new();
    let mut cur: Option<&dyn std::error::Error> = Some(e);
    while let Some(err) = cur {
        chain.push(err.to_string());
        cur = err.source();
    }
    chain
}

fn random_b64<const N: usize>() -> String {
    use base64::Engine;
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).expect("OS random number generator unavailable");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf)
}

/// Checks `https://<public_host>/deck-health` (validated TLS, nonce echo) and then
/// a `wss://<public_host>/ws` upgrade. `public_host` must be normalised.
pub async fn check_proxy(public_host: &str) -> ProxyCheck {
    let (name, port) = match public_host.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().unwrap_or(443)),
        None => (public_host, 443),
    };
    let resolved = match tokio::time::timeout(PROXY_TIMEOUT, tokio::net::lookup_host((name, port))).await {
        Ok(Ok(mut addrs)) => addrs.next().is_some(),
        _ => false,
    };
    if !resolved {
        log::info!("deck: proxy check {public_host}: name does not resolve");
        return ProxyCheck::Dns;
    }
    let client = match reqwest::Client::builder()
        .timeout(PROXY_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        // A WebSocket upgrade only exists in HTTP/1.1; h2 via ALPN never answers 101.
        .http1_only()
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            log::error!("deck: proxy check client: {e}");
            return ProxyCheck::Unreachable;
        }
    };

    let nonce = random_b64::<16>();
    let health = match client.get(health_url(public_host, &nonce)).send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            health_result(status, &body, &nonce)
        }
        Err(e) => {
            let chain = error_chain(&e);
            log::info!("deck: proxy check {public_host}: {}", chain.join(": "));
            classify_request_error(&chain, e.is_timeout())
        }
    };
    if health != ProxyCheck::Ok {
        log::info!("deck: proxy check {public_host}: health -> {health:?}");
        return health;
    }

    let upgrade = client
        .get(ws_url(public_host))
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", {
            use base64::Engine;
            let mut key = [0u8; 16];
            getrandom::fill(&mut key).expect("OS random number generator unavailable");
            base64::engine::general_purpose::STANDARD.encode(key)
        })
        .header("Origin", format!("https://{public_host}"))
        .send()
        .await;
    let result = match upgrade {
        Ok(resp) => upgrade_result(resp.status().as_u16()),
        Err(e) => {
            log::info!("deck: proxy ws check {public_host}: {}", error_chain(&e).join(": "));
            ProxyCheck::WebSocketBlocked
        }
    };
    log::info!("deck: proxy check {public_host}: {result:?}");
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::settings::DeckSettings;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    fn raw(list: &[(&str, &str)]) -> Vec<(String, IpAddr)> {
        list.iter().map(|(i, a)| ((*i).to_owned(), ip(a))).collect()
    }

    #[test]
    fn rank_addresses_prefers_default_route_private() {
        let ranked = rank_addresses(
            raw(&[
                ("wg0", "10.6.0.2"),
                ("wlan0", "100.72.1.4"),
                ("eno1", "192.168.14.20"),
                ("eno1", "fe80::1"),
                ("tun0", "172.20.0.5"),
            ]),
            Some("eno1"),
        );
        let ips: Vec<String> = ranked.iter().map(|a| a.ip.to_string()).collect();
        assert_eq!(ips, ["192.168.14.20", "172.20.0.5", "10.6.0.2", "100.72.1.4"]);
        assert!(ranked[0].default_route);
        assert_eq!(ranked[0].iface, "eno1");
        assert!(ranked[1..].iter().all(|a| !a.default_route));
    }

    #[test]
    fn rank_excludes_docker_and_virbr() {
        let ranked = rank_addresses(
            raw(&[
                ("docker0", "172.17.0.1"),
                ("br-3f2a", "172.18.0.1"),
                ("veth12", "169.254.3.3"),
                ("virbr0", "192.168.122.1"),
                ("lo", "127.0.0.1"),
                ("enp5s0", "192.168.1.10"),
            ]),
            None,
        );
        assert_eq!(
            ranked,
            vec![LanAddr {
                ip: ip("192.168.1.10"),
                iface: "enp5s0".into(),
                default_route: false
            }]
        );
    }

    #[test]
    fn default_route_iface_from_proc_net_route() {
        let text = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
            wg0\t0000060A\t00000000\t0001\t0\t0\t50\t00FFFFFF\t0\t0\t0\n\
            wlan0\t00000000\t010EA8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
            eno1\t00000000\t010EA8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n";
        assert_eq!(default_route_iface(text).as_deref(), Some("eno1"));
        assert_eq!(default_route_iface("Iface\tDestination\n"), None);
    }

    #[test]
    fn deck_url_uses_public_host_when_set() {
        let mut s = DeckSettings {
            port: 2943,
            ..DeckSettings::default()
        };
        assert_eq!(deck_url(&s, ip("192.168.1.10")), "http://192.168.1.10:2943/");
        s.public_host = Some("deck.example.de".into());
        assert_eq!(deck_url(&s, ip("192.168.1.10")), "https://deck.example.de/");
        assert_eq!(lan_url(ip("fd00::5"), 4000), "http://[fd00::5]:4000/");
    }

    #[test]
    fn qr_svg_is_svg() {
        let svg = qr_svg("http://192.168.1.10:2943/#pair=abc");
        assert!(svg.starts_with("<?xml") || svg.starts_with("<svg"), "{}", &svg[..svg.len().min(40)]);
        assert!(svg.contains("<svg") && svg.trim_end().ends_with("</svg>"));
        assert!(svg.len() > 500);
    }

    #[test]
    fn port_validation_rejects_80_and_0() {
        assert!(!valid_port(0));
        assert!(!valid_port(80));
        assert!(!valid_port(1023));
        assert!(valid_port(1024));
        assert!(valid_port(2943));
        assert!(valid_port(65535));
    }

    #[test]
    fn public_host_is_normalised_and_validated() {
        assert_eq!(normalize_public_host(" HTTPS://Deck.Example.de/ "), Ok("deck.example.de".into()));
        assert_eq!(normalize_public_host("http://deck.example.de"), Ok("deck.example.de".into()));
        assert_eq!(normalize_public_host("deck.example.de:8443"), Ok("deck.example.de:8443".into()));
        assert_eq!(normalize_public_host("nas"), Ok("nas".into()));
        for bad in [
            "",
            "deck example.de",
            "deck.example.de/path",
            "deck.example.de:84x3",
            "deck.example.de:",
            "deck.example.de:0",
            "deck.example.de:70000",
            "-deck.example.de",
            "deck..example.de",
            "user@deck.example.de",
            "deck.example.de?x=1",
            "ftp://deck.example.de",
        ] {
            assert_eq!(normalize_public_host(bad), Err(HostError::Invalid), "{bad:?}");
        }
        for ipish in ["192.168.1.10", "https://192.168.1.10/", "192.168.1.10:2943", "[fd00::1]", "fd00::1"] {
            assert_eq!(normalize_public_host(ipish), Err(HostError::IsIp), "{ipish:?}");
        }
    }

    const UFW_USER_RULES: &str = "*filter\n\
        :ufw-user-input - [0:0]\n\
        ### RULES ###\n\
        \n\
        ### tuple ### allow tcp 22 0.0.0.0/0 any 0.0.0.0/0 in\n\
        -A ufw-user-input -p tcp --dport 22 -j ACCEPT\n\
        \n\
        ### tuple ### allow tcp 3000:3100 0.0.0.0/0 any 192.168.0.0/16 in\n\
        -A ufw-user-input -p tcp --dport 3000:3100 -s 192.168.0.0/16 -j ACCEPT\n\
        \n\
        ### tuple ### deny tcp 2943 0.0.0.0/0 any 0.0.0.0/0 in\n\
        ### tuple ### allow udp 2943 0.0.0.0/0 any 0.0.0.0/0 in\n\
        ### tuple ### allow tcp 2943 0.0.0.0/0 any 0.0.0.0/0 out\n\
        ### tuple ### allow any 5000 0.0.0.0/0 any 0.0.0.0/0 in\n\
        \n\
        ### END RULES ###\n";

    #[test]
    fn firewall_parse_ufw_status() {
        assert!(ufw_rules_allow(UFW_USER_RULES, 22));
        assert!(ufw_rules_allow(UFW_USER_RULES, 3050), "range");
        assert!(ufw_rules_allow(UFW_USER_RULES, 5000), "proto any");
        assert!(!ufw_rules_allow(UFW_USER_RULES, 2943), "deny / udp / outgoing do not count");
        assert!(!ufw_rules_allow("", 2943));
        // `ufw allow 2943/tcp comment '...'`
        assert!(ufw_rules_allow(
            "### tuple ### allow tcp 2943 0.0.0.0/0 any 0.0.0.0/0 in comment=50656e6775696e\n",
            2943
        ));
        assert!(ufw_conf_enabled("# comment\nENABLED=yes\nLOGLEVEL=low\n"));
        assert!(!ufw_conf_enabled("ENABLED=no\n"));
        assert!(!ufw_conf_enabled(""));
        assert!(ufw_default_accepts("# x\nDEFAULT_INPUT_POLICY=\"ACCEPT\"\n"));
        assert!(!ufw_default_accepts("DEFAULT_INPUT_POLICY=\"DROP\"\n"));
        assert!(!ufw_default_accepts(""));
    }

    #[test]
    fn ufw_verdict_maps_read_results() {
        use std::io::{Error, ErrorKind};
        let ok = |s: &str| Ok::<String, Error>(s.to_owned());
        let denied = || Err::<String, Error>(Error::from(ErrorKind::PermissionDenied));
        let missing = || Err::<String, Error>(Error::from(ErrorKind::NotFound));
        let on = ok("ENABLED=yes\n");
        let drop = ok("DEFAULT_INPUT_POLICY=\"DROP\"\n");
        let allow = ok("### tuple ### allow tcp 2943 0.0.0.0/0 any 0.0.0.0/0 in\n");
        let fix = ufw_fix(2943);
        let blocked = FirewallStatus::Blocked { tool: "ufw".into(), fix_command: fix.clone() };
        let unknown = FirewallStatus::Unknown { tool: "ufw".into(), fix_command: fix };

        // root-only rule files (Debian/Ubuntu 0640): unknown, not blocked
        assert_eq!(ufw_verdict(2943, &on, &drop, &[denied(), denied()]), unknown);
        // readable and allowing wins over an unreadable sibling
        assert_eq!(ufw_verdict(2943, &on, &drop, &[allow, denied()]), FirewallStatus::OpenOrInactive);
        // readable, not allowing; missing user6.rules is fine
        assert_eq!(ufw_verdict(2943, &on, &drop, &[ok(""), missing()]), blocked);
        // off, or default ACCEPT
        assert_eq!(ufw_verdict(2943, &ok("ENABLED=no\n"), &drop, &[denied()]), FirewallStatus::OpenOrInactive);
        assert_eq!(
            ufw_verdict(2943, &on, &ok("DEFAULT_INPUT_POLICY=\"ACCEPT\""), &[denied()]),
            FirewallStatus::OpenOrInactive
        );
        // unreadable config
        assert_eq!(ufw_verdict(2943, &denied(), &drop, &[ok("")]), unknown);
        assert_eq!(ufw_verdict(2943, &on, &denied(), &[ok("")]), unknown);
        assert_eq!(
            serde_json::to_value(&unknown).unwrap(),
            serde_json::json!({"state": "unknown", "tool": "ufw", "fix_command": "ufw allow 2943/tcp comment 'Penguin Citizen deck'"})
        );
    }

    #[test]
    fn rank_drops_vm_and_overlay_interfaces_without_default_route() {
        let ranked = rank_addresses(
            raw(&[
                ("vboxnet0", "192.168.56.1"),
                ("vmnet8", "192.168.200.1"),
                ("lxdbr0", "10.10.10.1"),
                ("podman0", "10.88.0.1"),
                ("cni0", "10.22.0.1"),
                ("flannel.1", "10.244.0.0"),
                ("tailscale0", "100.101.1.2"),
                ("wlan0", "192.168.178.30"),
            ]),
            None,
        );
        let ifaces: Vec<&str> = ranked.iter().map(|a| a.iface.as_str()).collect();
        assert_eq!(ifaces, ["wlan0"]);
    }

    #[test]
    fn firewall_parse_firewalld_ports() {
        assert!(firewalld_ports_allow("8080/tcp 2943/tcp\n", 2943));
        assert!(firewalld_ports_allow("2900-3000/tcp", 2943));
        assert!(!firewalld_ports_allow("2943/udp 8080/tcp", 2943));
        assert!(!firewalld_ports_allow("29430/tcp", 2943));
        assert!(!firewalld_ports_allow("\n", 2943));
    }

    #[test]
    fn proxy_urls() {
        assert_eq!(health_url("deck.example.de", "n1"), "https://deck.example.de/deck-health?nonce=n1");
        assert_eq!(ws_url("deck.example.de:8443"), "https://deck.example.de:8443/ws");
    }

    #[test]
    fn proxy_result_mapping() {
        let ok = r#"{"app":"penguin-citizen","nonce":"n1"}"#;
        assert_eq!(health_result(200, ok, "n1"), ProxyCheck::Ok);
        assert_eq!(health_result(200, ok, "other"), ProxyCheck::WrongTarget);
        assert_eq!(health_result(200, "<html>NPM default site</html>", "n1"), ProxyCheck::WrongTarget);
        assert_eq!(health_result(301, "", "n1"), ProxyCheck::WrongTarget);
        assert_eq!(health_result(404, "", "n1"), ProxyCheck::WrongTarget);
        assert_eq!(health_result(403, "", "n1"), ProxyCheck::WrongTarget);
        assert_eq!(health_result(502, "Bad Gateway", "n1"), ProxyCheck::Unreachable);
        assert_eq!(health_result(504, "", "n1"), ProxyCheck::Unreachable);

        assert_eq!(upgrade_result(101), ProxyCheck::Ok);
        assert_eq!(upgrade_result(200), ProxyCheck::WebSocketBlocked);
        assert_eq!(upgrade_result(400), ProxyCheck::WebSocketBlocked);

        let chain = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            classify_request_error(
                &chain(&[
                    "error sending request",
                    "client error (Connect)",
                    "error:0A000086:SSL routines:tls_post_process_server_certificate:certificate verify failed",
                ]),
                false
            ),
            ProxyCheck::Certificate
        );
        assert_eq!(
            classify_request_error(&chain(&["error sending request", "tcp connect error", "Connection refused"]), false),
            ProxyCheck::Unreachable
        );
        assert_eq!(classify_request_error(&chain(&["operation timed out"]), true), ProxyCheck::Unreachable);
    }
}
