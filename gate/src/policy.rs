//! What the panel decides: which traps are on, and what happens to who is caught.

use ipnet::IpNet;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    /// First part of the path of every decoy.
    pub prefix: String,
    /// Refuse caught visitors at the check. Off: only watch.
    pub block: bool,
    pub block_hours: u32,
    /// How long a slow answer takes.
    pub drip_seconds: u32,
    pub folders: bool,
    pub secrets: bool,
    pub token: bool,
    pub notice: bool,
    pub login: bool,
    /// Addresses and networks that are never caught.
    pub allow: Vec<IpNet>,
    /// Gets a JSON message for every catch. Empty: none.
    pub webhook_url: String,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            prefix: "ops-archive".into(),
            block: true,
            block_hours: 24,
            drip_seconds: 20,
            folders: true,
            secrets: true,
            token: true,
            notice: true,
            login: true,
            allow: vec![],
            webhook_url: String::new(),
        }
    }
}

impl Policy {
    /// Err: what is wrong, for people.
    pub fn check(&self) -> Result<(), String> {
        if !valid_prefix(&self.prefix) {
            return Err("the path of the decoys is 3 to 40 lower case letters, digits and dashes".into());
        }
        if !(1..=24 * 365).contains(&self.block_hours) {
            return Err("block for 1 hour to a year".into());
        }
        if self.drip_seconds > 300 {
            return Err("a slow answer takes at most 300 seconds".into());
        }
        if !self.webhook_url.is_empty()
            && !(self.webhook_url.starts_with("https://") || self.webhook_url.starts_with("http://"))
        {
            return Err("the webhook starts with https:// or http://".into());
        }
        Ok(())
    }
}

pub fn valid_prefix(prefix: &str) -> bool {
    (3..=40).contains(&prefix.len())
        && prefix.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !prefix.starts_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_valid_and_bad_values_are_refused() {
        assert_eq!(Policy::default().check(), Ok(()));
        for prefix in ["", "ab", "a/b", "Upper", "-x-", "../etc"] {
            assert!(Policy { prefix: prefix.into(), ..Default::default() }.check().is_err(), "{prefix}");
        }
        assert!(Policy { block_hours: 0, ..Default::default() }.check().is_err());
        assert!(Policy { webhook_url: "file:///etc/passwd".into(), ..Default::default() }.check().is_err());
    }
}
