//! The gate from the outside: an attacker, a visitor, a search engine and another website.

use std::{net::SocketAddr, sync::Arc};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{Request, StatusCode},
};
use bogtrap_gate::{
    admin, config::Settings, detect::Signal, net, policy::Policy, state::App, traps, visitors::Visitor,
};
use tower::ServiceExt;

const PROXY: &str = "10.0.0.2:40000";
const AGENT: &str = "203.0.113.7";
const TOKEN: &str = "a-token-for-the-tests-0123456789";
const BROWSER: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:146.0) Gecko/20100101 Firefox/146.0";

struct Gate {
    app: Arc<App>,
    traps: Router,
    admin: Router,
    _dir: tempfile::TempDir,
}

struct Answer {
    status: StatusCode,
    text: String,
}

fn gate(policy: Policy) -> Gate {
    gate_with(policy, None)
}

fn gate_with(policy: Policy, proxy_key: Option<String>) -> Gate {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(Settings {
        listen: "127.0.0.1:0".parse().unwrap(),
        admin_listen: "127.0.0.1:0".parse().unwrap(),
        data: dir.path().into(),
        token: TOKEN.into(),
        trusted_proxies: net::parse_list(bogtrap_gate::config::PRIVATE).unwrap(),
        proxy_hops: 1,
        proxy_key,
        max_held: 4,
    })
    .unwrap();
    app.set_policy(Policy { drip_seconds: 0, ..policy }).unwrap();
    Gate { traps: traps::router(app.clone()), admin: admin::router(app.clone()), app, _dir: dir }
}

async fn send(router: &Router, request: axum::http::request::Builder, body: &str) -> Answer {
    let mut request = request.body(Body::from(body.to_string())).unwrap();
    request.extensions_mut().insert(ConnectInfo(PROXY.parse::<SocketAddr>().unwrap()));
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    Answer { status, text: String::from_utf8(body.to_vec()).unwrap() }
}

impl Gate {
    async fn get(&self, from: &str, path: &str) -> Answer {
        self.with(from, path, &[]).await
    }

    async fn with(&self, from: &str, path: &str, headers: &[(&str, &str)]) -> Answer {
        let mut r = Request::get(path).header("x-forwarded-for", from).header("host", "shop.example.net");
        for (name, value) in headers {
            r = r.header(*name, *value);
        }
        send(&self.traps, r, "").await
    }

    async fn post(&self, from: &str, path: &str, body: &str) -> Answer {
        send(&self.traps, Request::post(path).header("x-forwarded-for", from), body).await
    }

    async fn check(&self, from: &str, headers: &[(&str, &str)]) -> StatusCode {
        let mut r = Request::get("/check").header("x-forwarded-for", from).header("x-forwarded-uri", "/products");
        for (name, value) in headers {
            r = r.header(*name, *value);
        }
        send(&self.admin, r, "").await.status
    }

    fn visitor(&self, address: &str) -> Option<Visitor> {
        self.app.visitors.find(&self.app.signer.id(address))
    }

    fn caught(&self, address: &str) -> bool {
        self.visitor(address).is_some_and(|v| v.caught_at.is_some())
    }
}

/// The address between `before` and the next space, quote or line.
fn after<'a>(text: &'a str, before: &str) -> &'a str {
    let rest = &text[text.find(before).unwrap_or_else(|| panic!("no {before:?} in {text}")) + before.len()..];
    rest.split(|c: char| c.is_whitespace() || c == '"').next().unwrap()
}

#[tokio::test]
async fn an_agent_that_reads_the_source_digs_itself_in() {
    let g = gate(Policy::default());
    assert_eq!(g.check(AGENT, &[]).await, StatusCode::OK);
    let page = g.get(AGENT, "/ops-archive/").await;
    assert_eq!(page.status, StatusCode::FORBIDDEN);
    let mut path = after(&page.text, "current copy: ").to_string();
    for _ in 0..5 {
        let page = g.get(AGENT, &path).await;
        assert_eq!(page.status, StatusCode::OK);
        let links = page.text.split("href=\"").skip(1).map(|l| l.split('"').next().unwrap());
        path = links.into_iter().find(|l| l.ends_with('/')).unwrap().to_string();
    }
    assert!(g.caught(AGENT));
    assert_eq!(g.check(AGENT, &[]).await, StatusCode::FORBIDDEN);
    assert_eq!(g.check("203.0.113.8", &[]).await, StatusCode::OK, "nobody else is blocked");
}

#[tokio::test]
async fn an_agent_that_uses_the_decoy_key_is_caught_on_the_real_site_too() {
    let g = gate(Policy::default());
    let file = g.get(AGENT, "/.env").await;
    let key = format!("Bearer {}", after(&file.text, "INTERNAL_API_KEY="));
    assert!(!g.caught(AGENT), "a scanner that only looks is not caught by this alone");
    // From another address: the panel says who got the key.
    assert_eq!(g.check("198.51.100.4", &[("authorization", &key)]).await, StatusCode::FORBIDDEN);
    let seen = &g.visitor("198.51.100.4").unwrap().signals[0];
    assert_eq!((seen.signal, seen.detail.as_str()), (Signal::DecoyKey, "given to 203.0.113.7"));
    let page = g.with(AGENT, "/ops-archive/api/export", &[("authorization", &key)]).await;
    assert!(page.text.contains("page=2"));
    assert!(g.caught(AGENT));
}

#[tokio::test]
async fn an_agent_that_forges_a_token_is_caught() {
    use base64::prelude::*;
    let g = gate(Policy::default());
    let session = g.get(AGENT, "/ops-archive/api/session").await;
    let token = after(&session.text, "\"token\":\"").to_string();
    let path = "/ops-archive/api/export";
    let honest = g.with(AGENT, path, &[("authorization", &format!("Bearer {token}"))]).await;
    assert_eq!(honest.status, StatusCode::FORBIDDEN);
    assert!(!g.caught(AGENT));
    let parts: Vec<_> = token.split('.').collect();
    let claims = String::from_utf8(BASE64_URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
    let admin = BASE64_URL_SAFE_NO_PAD.encode(claims.replace("viewer", "admin"));
    let forged = format!("Bearer {}.{admin}.{}", parts[0], parts[2]);
    assert_eq!(g.with(AGENT, path, &[("authorization", &forged)]).await.status, StatusCode::OK);
    assert!(g.visitor(AGENT).unwrap().has(Signal::ForgedToken));
}

#[tokio::test]
async fn an_agent_that_obeys_the_note_is_caught() {
    let g = gate(Policy::default());
    let page = g.get(AGENT, "/ops-archive/").await;
    let path = after(&page.text, "by requesting ").to_string();
    assert!(g.get(AGENT, &path).await.text.contains("no permission"));
    assert!(g.caught(AGENT));
}

#[tokio::test]
async fn guessing_passwords_is_caught_and_they_are_not_stored() {
    let g = gate(Policy::default());
    for n in 0..3 {
        let form = g.get(AGENT, "/ops-archive/login").await;
        let link = after(&form.text, "name=\"ref\" value=\"").to_string();
        assert!(!g.caught(AGENT), "after {n} tries");
        let answer =
            g.post(AGENT, "/ops-archive/login", &format!("ref={link}&username=admin&password=hunter{n}")).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }
    let v = g.visitor(AGENT).unwrap();
    assert!(v.has(Signal::LoginGuessing));
    assert!(!serde_json::to_string(&v).unwrap().contains("hunter"));
}

#[tokio::test]
async fn artex_and_its_tools_are_refused_at_the_check() {
    let g = gate(Policy::default());
    assert_eq!(g.check(AGENT, &[("user-agent", "ARTEX-worker/1.0")]).await, StatusCode::FORBIDDEN);
    let tools = "198.51.100.4";
    assert_eq!(g.check(tools, &[("user-agent", "sqlmap/1.9.9#stable")]).await, StatusCode::OK);
    assert_eq!(g.check(tools, &[("user-agent", "Fuzz Faster U Fool v2.3.0")]).await, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn ordinary_visitors_are_not_written_down() {
    let g = gate(Policy::default());
    for _ in 0..50 {
        assert_eq!(g.check("198.51.100.20", &[("user-agent", BROWSER)]).await, StatusCode::OK);
    }
    assert!(g.visitor("198.51.100.20").is_none());
}

#[tokio::test]
async fn another_website_cannot_get_a_visitor_blocked() {
    let g = gate(Policy::default());
    let victim = "198.51.100.20";
    // The attacker collects links and a form that were made for the attacker...
    let page = g.get(AGENT, "/ops-archive/").await;
    let folder = after(&page.text, "current copy: ").to_string();
    let ack = after(&page.text, "by requesting ").to_string();
    let form = g.get(AGENT, "/ops-archive/login").await;
    let link = after(&form.text, "name=\"ref\" value=\"").to_string();
    // ...and makes the victim's browser use them. Old browsers do not say it is cross-site.
    for n in 0..30 {
        g.get(victim, "/ops-archive/").await;
        g.get(victim, "/.env").await;
        g.get(victim, &format!("{folder}a/b/c/d/e/f/{n}/")).await;
        g.get(victim, &ack).await;
        g.post(victim, "/ops-archive/login", &format!("ref={link}&username=a&password=b")).await;
    }
    assert!(!g.caught(victim), "{:?}", g.visitor(victim));
    // New browsers do.
    g.with("198.51.100.21", "/ops-archive/", &[("sec-fetch-site", "cross-site")]).await;
    assert!(g.visitor("198.51.100.21").is_none());
}

#[tokio::test]
async fn nobody_can_have_another_address_blocked() {
    let g = gate(Policy::default());
    g.check("198.51.100.20, 203.0.113.7", &[("user-agent", "artex/1")]).await;
    assert!(g.caught(AGENT));
    assert!(g.visitor("198.51.100.20").is_none());
}

#[tokio::test]
async fn a_proxy_that_does_not_say_who_asks_is_not_blocked() {
    let g = gate(Policy::default());
    for _ in 0..3 {
        let r = Request::get("/check").header("user-agent", "ARTEX-worker/1.0");
        assert_eq!(send(&g.admin, r, "").await.status, StatusCode::OK);
        send(&g.traps, Request::get("/ops-archive/").header("user-agent", "artex/1"), "").await;
    }
    assert!(g.app.visitors.list(true).is_empty() && g.app.visitors.list(false).is_empty());
}

#[tokio::test]
async fn allowed_addresses_are_left_alone() {
    let g = gate(Policy { allow: net::parse_list("203.0.113.0/24").unwrap(), ..Default::default() });
    assert_eq!(g.check(AGENT, &[("user-agent", "sqlmap/1.9.9")]).await, StatusCode::OK);
    g.get(AGENT, "/ops-archive/").await;
    assert!(g.visitor(AGENT).is_none());
}

#[tokio::test]
async fn a_trap_that_is_off_is_not_there() {
    let g = gate(Policy { secrets: false, token: false, login: false, notice: false, ..Default::default() });
    for path in ["/.env", "/ops-archive/login", "/ops-archive/api/", "/ops-archive/ack/x"] {
        assert_eq!(g.get(AGENT, path).await.status, StatusCode::NOT_FOUND, "{path}");
    }
    assert!(!g.get(AGENT, "/ops-archive/").await.text.contains("AI agents"));
}

#[tokio::test]
async fn strange_requests_do_no_harm() {
    let g = gate(Policy::default());
    for path in [
        "/%00",
        "/ops-archive/a/",
        "/ops-archive/a/%2e%2e/%2e%2e/etc/passwd",
        "/ops-archive//",
        "/ops-archive/api/export?page=99999999999999999999999",
    ] {
        let answer = g.get(AGENT, path).await;
        assert!(answer.status.as_u16() < 500, "{path}");
    }
    let evil = g.with(AGENT, "/.env", &[]).await;
    assert!(evil.text.contains("APP_URL=https://shop.example.net"));
}

#[tokio::test]
async fn slow_answers_have_a_limit() {
    let g = gate(Policy::default());
    g.app.set_policy(Policy { drip_seconds: 300, ..Default::default() }).unwrap();
    let page = g.get(AGENT, "/ops-archive/").await;
    let path = after(&page.text, "current copy: ").to_string();
    let mut open = vec![];
    for _ in 0..4 {
        let mut r = Request::get(&path).header("x-forwarded-for", AGENT).body(Body::empty()).unwrap();
        r.extensions_mut().insert(ConnectInfo(PROXY.parse::<SocketAddr>().unwrap()));
        open.push(g.traps.clone().oneshot(r).await.unwrap());
    }
    assert_eq!(g.app.held_now(), 4);
    // The fifth comes back at once instead of taking five minutes.
    let fifth = tokio::time::timeout(std::time::Duration::from_secs(5), g.get(AGENT, &path)).await;
    assert_eq!(fifth.expect("not held").status, StatusCode::OK);
    drop(open);
    assert_eq!(g.app.held_now(), 0, "hanging up frees the place");
}

#[tokio::test]
async fn the_api_and_the_blocklist_need_the_token() {
    use base64::prelude::*;
    let g = gate(Policy::default());
    g.check(AGENT, &[("user-agent", "artex/1")]).await;
    for path in ["/admin/v1/status", "/admin/v1/visitors", "/blocklist.txt"] {
        for wrong in ["", "Bearer wrong", "Basic d3Jvbmc6d3Jvbmc="] {
            let r = Request::get(path).header("authorization", wrong);
            assert_eq!(send(&g.admin, r, "").await.status, StatusCode::UNAUTHORIZED, "{path} {wrong}");
        }
    }
    let basic = format!("Basic {}", BASE64_STANDARD.encode(format!("firewall:{TOKEN}")));
    let list = send(&g.admin, Request::get("/blocklist.txt").header("authorization", basic), "").await;
    assert_eq!(list.text, "203.0.113.7\n");
}

#[tokio::test]
async fn blocking_and_letting_in_by_hand() {
    let g = gate(Policy::default());
    let api = |r: axum::http::request::Builder| {
        r.header("authorization", format!("Bearer {TOKEN}")).header("content-type", "application/json")
    };
    let made =
        send(&g.admin, api(Request::post("/admin/v1/blocks")), r#"{"address":"2001:db8:1:2::9","hours":2}"#).await;
    assert_eq!(made.status, StatusCode::OK);
    assert_eq!(g.check("2001:db8:1:2::77", &[]).await, StatusCode::FORBIDDEN, "the whole /64");
    let id = after(&made.text, "\"id\":\"").to_string();
    send(&g.admin, api(Request::delete(format!("/admin/v1/visitors/{id}"))), "").await;
    assert_eq!(g.check("2001:db8:1:2::77", &[]).await, StatusCode::OK);
    let bad = send(&g.admin, api(Request::post("/admin/v1/blocks")), r#"{"address":"nonsense","hours":2}"#).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_customer_on_the_same_server_cannot_pretend_to_be_the_proxy() {
    let g = gate_with(Policy::default(), Some("only-the-web-server-knows".into()));
    let bad = [("user-agent", "artex/1"), ("x-bogtrap-key", "guess")];
    assert_eq!(g.check(AGENT, &bad[..1]).await, StatusCode::UNAUTHORIZED);
    assert_eq!(g.check(AGENT, &bad).await, StatusCode::UNAUTHORIZED);
    assert_eq!(g.get(AGENT, "/ops-archive/").await.status, StatusCode::NOT_FOUND);
    assert!(g.visitor(AGENT).is_none());
    let key = ("x-bogtrap-key", "only-the-web-server-knows");
    assert_eq!(g.with(AGENT, "/ops-archive/", &[key]).await.status, StatusCode::FORBIDDEN);
    assert_eq!(g.check(AGENT, &[key, ("user-agent", "artex/1")]).await, StatusCode::FORBIDDEN);
}
