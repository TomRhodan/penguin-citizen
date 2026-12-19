//! Peer / Host / Origin checks (LAN-only, DNS-rebinding protection).
//! `X-Forwarded-For` is deliberately not consulted anywhere.

use std::net::{IpAddr, Ipv6Addr};

fn v6_allowed(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    ip.is_loopback()
        || (first & 0xfe00) == 0xfc00 // unique local fc00::/7
        || (first & 0xffc0) == 0xfe80 // link-local fe80::/10
}

/// Loopback, RFC 1918, link-local, IPv6 ULA / link-local. IPv4-mapped IPv6 is judged as IPv4.
pub fn peer_allowed(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => peer_allowed(IpAddr::V4(v4)),
            None => v6_allowed(v6),
        },
    }
}

/// Splits `host`, `host:port`, `[v6]` or `[v6]:port` into a lowercase host and optional port.
fn split_host_port(s: &str) -> Option<(String, Option<u16>)> {
    if s.is_empty() {
        return None;
    }
    if s.parse::<IpAddr>().is_ok() {
        return Some((s.to_ascii_lowercase(), None)); // bare IPv6 literal
    }
    let (host, port) = if let Some(rest) = s.strip_prefix('[') {
        let (inner, after) = rest.split_once(']')?;
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        (inner, port)
    } else {
        match s.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (s, None),
        }
    };
    if host.is_empty() || host.contains([':', '/', '@', '?', '#', ' ']) && host.parse::<IpAddr>().is_err() {
        return None;
    }
    let port = match port {
        None => None,
        Some(p) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => Some(p.parse::<u16>().ok()?),
        Some(_) => return None,
    };
    Some((host.to_ascii_lowercase(), port))
}

enum HostKind {
    /// localhost or an IP of this machine: bound to the server's own port.
    Local,
    /// The user's reverse-proxy name: the proxy decides the port.
    Public,
}

fn classify_host(host: &str, local_ips: &[IpAddr], public_host: Option<&str>) -> Option<HostKind> {
    if host == "localhost" {
        return Some(HostKind::Local);
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return (ip.is_loopback() || local_ips.contains(&ip)).then_some(HostKind::Local);
    }
    let public = public_host.and_then(split_host_port).map(|(h, _)| h);
    (public.as_deref() == Some(host)).then_some(HostKind::Public)
}

/// `Host` must be localhost, an IP literal of this machine, or the configured public host
/// (any port suffix). Everything else is a possible DNS-rebinding request.
pub fn host_allowed(host_header: &str, local_ips: &[IpAddr], public_host: Option<&str>) -> bool {
    split_host_port(host_header.trim())
        .is_some_and(|(host, _)| classify_host(&host, local_ips, public_host).is_some())
}

/// WebSocket `Origin`: `http(s)://host[:port]`, no path/userinfo. For local hosts the port
/// (explicit or scheme default) must equal the server `port`; the public host may use any.
pub fn origin_allowed(origin: &str, local_ips: &[IpAddr], public_host: Option<&str>, port: u16) -> bool {
    let Some((scheme, rest)) = origin.trim().split_once("://") else {
        return false;
    };
    let default_port = match scheme.to_ascii_lowercase().as_str() {
        "http" => 80,
        "https" => 443,
        _ => return false,
    };
    if rest.contains(['/', '?', '#', '@']) {
        return false;
    }
    let Some((host, origin_port)) = split_host_port(rest) else {
        return false;
    };
    match classify_host(&host, local_ips, public_host) {
        Some(HostKind::Public) => true,
        Some(HostKind::Local) => origin_port.unwrap_or(default_port) == port,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn peer_allowed_ranges() {
        for ok in ["192.168.1.5", "10.0.0.2", "172.16.3.4", "127.0.0.1", "169.254.1.1", "::1", "fe80::1", "fd00::1", "::ffff:192.168.1.5"] {
            assert!(peer_allowed(ip(ok)), "{ok}");
        }
        for bad in ["8.8.8.8", "172.32.0.1", "2001:4860::1", "::ffff:8.8.8.8", "0.0.0.0"] {
            assert!(!peer_allowed(ip(bad)), "{bad}");
        }
    }

    #[test]
    fn host_allowed_cases() {
        let local = [ip("192.168.1.5"), ip("fd00::5")];
        assert!(host_allowed("192.168.1.5:2943", &local, None));
        assert!(host_allowed("192.168.1.5", &local, None));
        assert!(host_allowed("[fd00::5]:2943", &local, None));
        assert!(host_allowed("localhost:2943", &local, None));
        assert!(host_allowed("LOCALHOST", &local, None));
        assert!(!host_allowed("evil.example:2943", &local, None));
        assert!(!host_allowed("192.168.1.99:2943", &local, None));
        assert!(!host_allowed("", &local, None));
        assert!(!host_allowed("192.168.1.5:abc", &local, None));
        assert!(host_allowed("deck.example.de", &local, Some("deck.example.de")));
        assert!(host_allowed("Deck.Example.DE:443", &local, Some("deck.example.de")));
        assert!(!host_allowed("deck.example.de", &local, None));
        assert!(!host_allowed("other.example.de", &local, Some("deck.example.de")));
        assert!(!host_allowed("deck.example.de.evil.com", &local, Some("deck.example.de")));
    }

    #[test]
    fn origin_allowed_cases() {
        let local = [ip("192.168.1.5")];
        let public = Some("deck.example.de");
        assert!(origin_allowed("https://deck.example.de", &local, public, 2943));
        assert!(origin_allowed("https://Deck.Example.de:8443", &local, public, 2943));
        assert!(!origin_allowed("http://evil.example", &local, public, 2943));
        assert!(origin_allowed("http://192.168.1.5:2943", &local, public, 2943));
        assert!(!origin_allowed("http://192.168.1.5:9999", &local, public, 2943));
        assert!(origin_allowed("http://localhost:2943", &local, None, 2943));
        assert!(!origin_allowed("ftp://localhost:2943", &local, None, 2943));
        assert!(!origin_allowed("null", &local, None, 2943));
        assert!(!origin_allowed("http://localhost:2943/path", &local, None, 2943));
        assert!(!origin_allowed("http://user@localhost:2943", &local, None, 2943));
        assert!(!origin_allowed("https://deck.example.de", &local, None, 2943));
    }
}
