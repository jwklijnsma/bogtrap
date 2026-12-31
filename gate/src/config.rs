//! Settings of the program itself, all from the environment. What the traps do is in policy.rs.

use std::{net::SocketAddr, path::PathBuf};

use ipnet::IpNet;

pub struct Settings {
    /// The decoys: what your proxy sends attackers to.
    pub listen: SocketAddr,
    /// The check for your proxy, the blocklist, the metrics and the admin API. Keep it private.
    pub admin_listen: SocketAddr,
    pub data: PathBuf,
    /// Shared secret between the panel and the admin API.
    pub token: String,
    /// X-Forwarded-For only counts when it comes from one of these.
    pub trusted_proxies: Vec<IpNet>,
    /// How many proxies add to X-Forwarded-For before a request gets here.
    pub proxy_hops: usize,
    /// Slow answers at the same time. Above this, answers are sent at once.
    pub max_held: usize,
}

pub const PRIVATE: &str = "10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,127.0.0.0/8,::1/128,fc00::/7";

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn parsed<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match var(name) {
        None => Ok(default),
        Some(v) => v.parse().map_err(|_| format!("{name}: cannot read {v:?}")),
    }
}

impl Settings {
    pub fn from_env() -> Result<Self, String> {
        let token = match (var("TP_GATE_TOKEN"), var("TP_GATE_TOKEN_FILE")) {
            (Some(t), _) => t,
            (None, Some(f)) => {
                std::fs::read_to_string(&f).map_err(|e| format!("TP_GATE_TOKEN_FILE {f}: {e}"))?.trim().to_string()
            }
            (None, None) => return Err("set TP_GATE_TOKEN (openssl rand -hex 32)".into()),
        };
        if token.len() < 24 {
            return Err("TP_GATE_TOKEN is too short: use at least 24 characters".into());
        }
        let proxies = var("TP_TRUSTED_PROXIES").unwrap_or_else(|| PRIVATE.into());
        Ok(Self {
            listen: parsed("TP_LISTEN", "0.0.0.0:7000".parse().unwrap())?,
            admin_listen: parsed("TP_ADMIN_LISTEN", "0.0.0.0:7001".parse().unwrap())?,
            data: var("TP_DATA").unwrap_or_else(|| "/data".into()).into(),
            token,
            trusted_proxies: crate::net::parse_list(&proxies).map_err(|bad| format!("TP_TRUSTED_PROXIES: {bad}"))?,
            proxy_hops: parsed("TP_PROXY_HOPS", 1usize)?.max(1),
            max_held: parsed("TP_MAX_HELD", 256usize)?,
        })
    }
}
