//! Who is asking: the address behind the proxy, and lists of addresses.

use std::net::{IpAddr, Ipv6Addr};

use axum::http::HeaderMap;
use ipnet::IpNet;

/// Addresses and networks, separated by commas, spaces or lines. Err: the one that is wrong.
pub fn parse_list(text: &str) -> Result<Vec<IpNet>, String> {
    text.split([',', ' ', '\n', '\r', '\t'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            word.parse::<IpNet>()
                .or_else(|_| word.parse::<IpAddr>().map(|ip| IpNet::from(ip.to_canonical())))
                .map_err(|_| word.to_string())
        })
        .collect()
}

pub fn contains(list: &[IpNet], ip: IpAddr) -> bool {
    list.iter().any(|net| net.contains(&ip))
}

/// The client's address. None: a proxy asked and did not say for whom.
///
/// Every proxy adds the address it sees to the end of X-Forwarded-For. What is before those
/// entries was written by the client, which could name any address and have it blocked.
pub fn client(peer: IpAddr, headers: &HeaderMap, trusted: &[IpNet], hops: usize) -> Option<IpAddr> {
    let peer = peer.to_canonical();
    if !contains(trusted, peer) {
        return Some(peer);
    }
    let entries: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect();
    let entry = entries.get(entries.len().checked_sub(hops)?)?;
    entry.parse::<IpAddr>().ok().map(|ip| ip.to_canonical())
}

/// One visitor: an IPv4 address, or the /64 a single IPv6 user has.
pub fn key(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            let network = Ipv6Addr::from(u128::from(v6) >> 64 << 64);
            format!("{network}/64")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(value: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", value.parse().unwrap());
        h
    }

    fn ask(peer: &str, forwarded: Option<&str>, hops: usize) -> Option<String> {
        let trusted = parse_list(crate::config::PRIVATE).unwrap();
        let h = forwarded.map(headers).unwrap_or_default();
        client(peer.parse().unwrap(), &h, &trusted, hops).map(|ip| ip.to_string())
    }

    #[test]
    fn a_client_cannot_pretend_to_be_somebody_else() {
        // It sent "198.51.100.9" itself; the proxy added the real address.
        assert_eq!(ask("10.0.0.2", Some("198.51.100.9, 203.0.113.7"), 1).unwrap(), "203.0.113.7");
        assert_eq!(ask("10.0.0.2", Some("198.51.100.9, 192.168.1.50"), 1).unwrap(), "192.168.1.50");
        // Not from a proxy: the header means nothing.
        assert_eq!(ask("203.0.113.7", Some("198.51.100.9"), 1).unwrap(), "203.0.113.7");
    }

    #[test]
    fn two_proxies() {
        assert_eq!(ask("10.0.0.2", Some("198.51.100.9, 203.0.113.7, 172.68.0.1"), 2).unwrap(), "203.0.113.7");
        assert_eq!(ask("10.0.0.2", Some("172.68.0.1"), 2), None);
    }

    #[test]
    fn a_proxy_that_does_not_say_who_is_asking() {
        assert_eq!(ask("10.0.0.2", None, 1), None);
        assert_eq!(ask("10.0.0.2", Some("unknown"), 1), None);
    }

    #[test]
    fn ipv6_visitors_are_a_whole_network() {
        assert_eq!(key("2001:db8:1:2:aaaa::1".parse().unwrap()), "2001:db8:1:2::/64");
        assert_eq!(ask("::ffff:10.0.0.2", Some("::ffff:203.0.113.7"), 1).unwrap(), "203.0.113.7");
    }

    #[test]
    fn lists() {
        assert_eq!(parse_list("192.168.1.0/24, 203.0.113.7\n2001:db8::/32").unwrap().len(), 3);
        assert_eq!(parse_list("192.168.1.0/24 nonsense"), Err("nonsense".into()));
    }
}
