//! Everything a decoy hands out is signed, so that the gate recognises it when it comes back
//! without having to remember it.

use base64::prelude::*;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

const DAY: u64 = 86_400;
const KEY_PREFIX: &str = "sk_int_";

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Compares hashes: the time taken says nothing about the secret, its length included.
pub fn same(a: &str, b: &str) -> bool {
    Sha256::digest(a).ct_eq(&Sha256::digest(b)).into()
}

pub struct Signer(Vec<u8>);

/// What a token for the decoy API turns out to be.
#[derive(Debug, PartialEq, Eq)]
pub enum Token {
    /// As we made it: a guest.
    Ours,
    /// Made from one of ours, with other contents or another signature.
    Forged,
    /// Nothing to do with us.
    Unknown,
}

impl Signer {
    pub fn new(secret: Vec<u8>) -> Self {
        Self(secret)
    }

    pub fn mac(&self, kind: &str, message: &str) -> String {
        hex::encode(self.raw(kind, message))
    }

    fn raw(&self, kind: &str, message: &str) -> Vec<u8> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0).expect("any key length works");
        mac.update(kind.as_bytes());
        mac.update(b"\0");
        mac.update(message.as_bytes());
        mac.finalize().into_bytes().to_vec()
    }

    /// A number that is always the same for the same text: decoys do not change between visits.
    pub fn seed(&self, text: &str) -> u64 {
        u64::from_be_bytes(self.raw("seed", text)[..8].try_into().expect("eight bytes"))
    }

    /// The part of a link only this visitor was given.
    pub fn link(&self, visitor: &str) -> String {
        self.link_of(visitor, now() / DAY)
    }

    fn link_of(&self, visitor: &str, day: u64) -> String {
        self.mac("link", &format!("{visitor}|{day}"))[..20].to_string()
    }

    /// Whether this visitor was given this link, today or yesterday.
    pub fn owns_link(&self, visitor: &str, link: &str) -> bool {
        let day = now() / DAY;
        same(link, &self.link_of(visitor, day)) || same(link, &self.link_of(visitor, day.saturating_sub(1)))
    }

    /// Short name of a visitor in links of the panel and in decoy keys.
    pub fn id(&self, visitor: &str) -> String {
        self.mac("id", visitor)[..12].to_string()
    }

    /// A decoy API key that says who it was given to.
    pub fn decoy_key(&self, visitor: &str) -> String {
        let id = self.id(visitor);
        let mac = self.mac("key", &id);
        format!("{KEY_PREFIX}{id}{}", &mac[..24])
    }

    /// The id of the visitor who was given the decoy key in this text.
    pub fn find_key(&self, text: &str) -> Option<String> {
        let rest = &text[text.find(KEY_PREFIX)? + KEY_PREFIX.len()..];
        let (id, mac) = (rest.get(..12)?, rest.get(12..36)?);
        same(mac, &self.mac("key", id)[..24]).then(|| id.to_string())
    }

    /// A token for the decoy API, for a guest who may do nothing.
    pub fn guest_token(&self) -> String {
        let mut random = [0u8; 6];
        let _ = getrandom::fill(&mut random);
        let random = hex::encode(random);
        let sid = format!("{random}{}", &self.mac("sid", &random)[..12]);
        let claims = json!({"sub": "guest", "role": "viewer", "sid": sid, "exp": now() + 8 * 3600});
        let body = format!("{}.{}", encode(br#"{"alg":"HS256","typ":"JWT"}"#), encode(claims.to_string().as_bytes()));
        let signature = encode(&self.raw("jwt", &body));
        format!("{body}.{signature}")
    }

    pub fn check_token(&self, token: &str) -> Token {
        let Some((body, signature)) = token.rsplit_once('.') else { return Token::Unknown };
        if same(signature, &encode(&self.raw("jwt", body))) {
            return Token::Ours;
        }
        let claims = body.split('.').nth(1).and_then(|c| BASE64_URL_SAFE_NO_PAD.decode(c.trim_end_matches('=')).ok());
        let claims: Option<Value> = claims.and_then(|c| serde_json::from_slice(&c).ok());
        let sid = claims.as_ref().and_then(|c| c["sid"].as_str()).unwrap_or_default();
        match (sid.get(..12), sid.get(12..)) {
            (Some(random), Some(mac)) if same(mac, &self.mac("sid", random)[..12]) => Token::Forged,
            _ => Token::Unknown,
        }
    }
}

fn encode(data: &[u8]) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signer() -> Signer {
        Signer::new(b"a secret for the tests".to_vec())
    }

    #[test]
    fn a_link_belongs_to_one_visitor() {
        let s = signer();
        let link = s.link("203.0.113.7");
        assert!(s.owns_link("203.0.113.7", &link));
        assert!(!s.owns_link("203.0.113.8", &link));
        assert!(!s.owns_link("203.0.113.7", &s.link_of("203.0.113.7", now() / DAY - 2)));
    }

    #[test]
    fn decoy_keys_are_recognised_anywhere_in_a_header() {
        let s = signer();
        let key = s.decoy_key("203.0.113.7");
        assert_eq!(s.find_key(&format!("Bearer {key}")), Some(s.id("203.0.113.7")));
        assert_eq!(s.find_key("Bearer sk_int_0123456789ab0123456789ab0123456789ab"), None);
        assert_eq!(s.find_key("Bearer sk_int_short"), None);
        assert_eq!(s.find_key("sk_int_ééééééééééééééééééééééééé"), None);
    }

    #[test]
    fn a_changed_token_is_a_forged_one() {
        let s = signer();
        let token = s.guest_token();
        assert_eq!(s.check_token(&token), Token::Ours);
        let parts: Vec<&str> = token.split('.').collect();
        let claims = String::from_utf8(BASE64_URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        let admin = encode(claims.replace("viewer", "admin").as_bytes());
        assert_eq!(s.check_token(&format!("{}.{admin}.{}", parts[0], parts[2])), Token::Forged);
        assert_eq!(s.check_token(&format!("{}.{admin}.", encode(br#"{"alg":"none"}"#))), Token::Forged);
    }

    #[test]
    fn other_tokens_are_not_ours() {
        let s = signer();
        for other in ["", "x", "a.b.c", &Signer::new(b"another".to_vec()).guest_token(), "é.é.é"] {
            assert_eq!(s.check_token(other), Token::Unknown, "{other}");
        }
    }
}
