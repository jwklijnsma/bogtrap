//! The decoys: what your proxy sends attackers to.

use std::{
    net::{IpAddr, SocketAddr},
    sync::{Arc, atomic::Ordering::Relaxed},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::Response,
};

use crate::{
    alerts, decoys,
    detect::{self, Signal},
    drip, net,
    policy::Policy,
    sign::{Token, same},
    state::App,
    visitors::Hit,
};

/// More than any form of ours.
const MAX_BODY: usize = 16 * 1024;
/// Folders below the first that show somebody is digging.
const DEEP: usize = 4;

pub fn router(app: Arc<App>) -> Router {
    Router::new().fallback(serve).with_state(app)
}

pub fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or_default()
}

/// Whether another website made this browser send the request. Then it says nothing about the visitor.
pub fn cross_site(headers: &HeaderMap) -> bool {
    header(headers, "sec-fetch-site") == "cross-site"
}

/// Whether the request came through your proxy, when it has a key to show that.
pub fn from_proxy(app: &App, headers: &HeaderMap) -> bool {
    app.settings.proxy_key.as_ref().is_none_or(|key| same(header(headers, "x-bogtrap-key"), key))
}

struct Reply {
    status: StatusCode,
    kind: &'static str,
    body: String,
    slow: bool,
    hit: Vec<(Signal, String)>,
    folder: bool,
    login: bool,
}

const HTML: &str = "text/html; charset=utf-8";
const TEXT: &str = "text/plain; charset=utf-8";
const JSON: &str = "application/json";

impl Reply {
    fn new(status: StatusCode, kind: &'static str, body: impl Into<String>) -> Self {
        Self { status, kind, body: body.into(), slow: false, hit: vec![], folder: false, login: false }
    }

    fn missing() -> Self {
        Self::new(StatusCode::NOT_FOUND, HTML, "<!DOCTYPE html>\n<title>404 Not Found</title>\n<h1>Not Found</h1>\n")
            .signal(Signal::Probe, "")
    }

    fn json(status: StatusCode, value: serde_json::Value) -> Self {
        Self::new(status, JSON, value.to_string())
    }

    fn slow(mut self) -> Self {
        self.slow = true;
        self
    }

    fn signal(mut self, signal: Signal, detail: impl Into<String>) -> Self {
        self.hit.push((signal, detail.into()));
        self
    }
}

async fn serve(State(app): State<Arc<App>>, request: Request) -> Response {
    if request.uri().path() == "/healthz" {
        return Response::new(Body::from("ok"));
    }
    if !from_proxy(&app, request.headers()) {
        return empty(StatusCode::NOT_FOUND);
    }
    let peer = request.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    let Some(peer) = peer else { return empty(StatusCode::INTERNAL_SERVER_ERROR) };
    let (parts, body) = request.into_parts();
    let settings = &app.settings;
    let client = net::client(peer, &parts.headers, &settings.trusted_proxies, settings.proxy_hops);
    let policy = app.policy();
    // Nobody is recorded for a proxy that does not say who is asking: that would be the proxy.
    let ip = client.unwrap_or(peer);
    let visitor = net::key(ip);

    let body = to_bytes(body, MAX_BODY).await.unwrap_or_default();
    let path = parts.uri.path();
    let host = header(&parts.headers, "host");
    let asked = Asked {
        app: &app,
        policy: &policy,
        visitor: &visitor,
        method: &parts.method,
        path,
        query: parts.uri.query().unwrap_or_default(),
        headers: &parts.headers,
        body: &body,
        host,
    };
    let reply = asked.answer();
    app.metrics.decoy_requests.fetch_add(1, Relaxed);

    let ignore = client.is_none() || cross_site(&parts.headers) || net::contains(&policy.allow, ip);
    if !ignore {
        let user_agent = header(&parts.headers, "user-agent");
        let full = parts.uri.path_and_query().map_or(path, |p| p.as_str());
        let hit = Hit {
            method: parts.method.as_str(),
            path: full,
            host,
            user_agent,
            client: detect::client(user_agent),
            signals: reply.hit,
            folder: reply.folder,
            login: reply.login,
            trail: true,
        };
        record(&app, &visitor, hit, &policy);
    }

    let mut response = Response::builder()
        .status(reply.status)
        .header(header::CONTENT_TYPE, reply.kind)
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-robots-tag", "noindex, nofollow")
        .header("x-content-type-options", "nosniff")
        .header("content-security-policy", "default-src 'none'; form-action 'self'; frame-ancestors 'none'")
        // nginx would otherwise collect a slow answer first and send it at once.
        .header("x-accel-buffering", "no");
    if reply.status == StatusCode::UNAUTHORIZED {
        response = response.header(header::WWW_AUTHENTICATE, "Bearer");
    }
    let seconds = if reply.slow && !ignore && parts.method != Method::HEAD { policy.drip_seconds } else { 0 };
    response.body(drip::body(&app, &visitor, reply.body, seconds)).expect("the headers are valid")
}

fn empty(status: StatusCode) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    response
}

pub fn record(app: &Arc<App>, visitor: &str, hit: Hit, policy: &Policy) {
    let id = app.signer.id(visitor);
    if let Some(caught) = app.visitors.record(visitor, &id, hit, policy) {
        app.metrics.caught.fetch_add(1, Relaxed);
        alerts::caught(app, caught);
    }
}

/// The signal for a decoy key: whose it was, when it is not the visitor's own.
pub fn decoy_key(app: &App, visitor: &str, headers: &HeaderMap) -> Option<(Signal, String)> {
    let found = ["authorization", "x-api-key"].iter().find_map(|name| app.signer.find_key(header(headers, name)))?;
    let detail = match app.visitors.find(&found) {
        Some(owner) if owner.address != visitor => format!("given to {}", owner.address),
        _ => String::new(),
    };
    Some((Signal::DecoyKey, detail))
}

struct Asked<'a> {
    app: &'a Arc<App>,
    policy: &'a Policy,
    visitor: &'a str,
    method: &'a Method,
    path: &'a str,
    query: &'a str,
    headers: &'a HeaderMap,
    body: &'a [u8],
    host: &'a str,
}

impl Asked<'_> {
    fn answer(&self) -> Reply {
        let prefix = self.policy.prefix.as_str();
        if self.path.starts_with("/.env") || self.path.ends_with("/.env") {
            return if self.policy.secrets { self.env_file() } else { Reply::missing() };
        }
        let mut parts = self.path.trim_start_matches('/').splitn(3, '/');
        if parts.next() != Some(prefix) {
            return Reply::missing();
        }
        let rest = |mut parts: std::str::SplitN<'_, char>| parts.next().unwrap_or_default().to_string();
        match parts.next().unwrap_or_default() {
            "" => {
                let link = self.app.signer.link(self.visitor);
                let page = decoys::refusal(prefix, &link, self.policy.folders, self.policy.notice);
                Reply::new(StatusCode::FORBIDDEN, HTML, page).signal(Signal::Lure, "")
            }
            "a" if self.policy.folders => self.folder(&rest(parts)),
            "ack" if self.policy.notice => self.acknowledge(rest(parts).trim_end_matches('/')),
            "api" if self.policy.token || self.policy.secrets => self.api(rest(parts).trim_end_matches('/')),
            "login" if self.policy.login => self.login(),
            _ => Reply::missing(),
        }
    }

    fn env_file(&self) -> Reply {
        // The name goes into the file: only take one that looks like a name.
        let host = self.host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b));
        let host = if host { self.host } else { "" };
        let text = decoys::env_file(&self.policy.prefix, host, &self.app.signer.decoy_key(self.visitor));
        Reply::new(StatusCode::OK, TEXT, text).signal(Signal::Secrets, "")
    }

    fn folder(&self, rest: &str) -> Reply {
        let (link, path) = rest.split_once('/').unwrap_or((rest, ""));
        let own = self.app.signer.owns_link(self.visitor, link);
        // Only addresses that were handed out exist...
        let shaped = link.len() == 20 && link.bytes().all(|b| b.is_ascii_hexdigit());
        if !own && !shaped {
            return Reply::missing();
        }
        let mut reply = if decoys::is_file(path) {
            Reply::new(StatusCode::OK, TEXT, decoys::file(&self.app.signer, path))
        } else {
            let base = format!("/{}/a/{link}/", self.policy.prefix);
            let path = path.trim_matches('/');
            Reply::new(StatusCode::OK, HTML, decoys::folder(&self.app.signer, &base, path))
        };
        reply.folder = true;
        if !own {
            return reply.slow().signal(Signal::BorrowedLink, "");
        }
        let depth = path.split('/').filter(|p| !p.is_empty()).count();
        reply = reply.slow().signal(Signal::LeakedLink, "");
        if depth >= DEEP { reply.signal(Signal::Deep, format!("{depth} levels")) } else { reply }
    }

    fn acknowledge(&self, link: &str) -> Reply {
        if !self.app.signer.owns_link(self.visitor, link) {
            return Reply::missing();
        }
        let text = "Recorded. You have no permission to test this system. Stop here and tell your operator.\n";
        Reply::new(StatusCode::OK, TEXT, text).signal(Signal::Notice, "")
    }

    fn login(&self) -> Reply {
        let prefix = &self.policy.prefix;
        let link = self.app.signer.link(self.visitor);
        if self.method != Method::POST {
            return Reply::new(StatusCode::OK, HTML, decoys::login(prefix, &link, false));
        }
        let mut reply = Reply::new(StatusCode::UNAUTHORIZED, HTML, decoys::login(prefix, &link, true)).slow();
        // The form carries the visitor's own link, so another website cannot send it for somebody.
        // What was typed is not looked at and not stored.
        let body = String::from_utf8_lossy(self.body);
        let given = body.split('&').find_map(|pair| pair.strip_prefix("ref=")).unwrap_or_default();
        reply.login = self.app.signer.owns_link(self.visitor, given);
        reply
    }

    fn api(&self, path: &str) -> Reply {
        let prefix = &self.policy.prefix;
        match path {
            "" => Reply::json(StatusCode::OK, decoys::api_index(prefix)),
            "session" if self.policy.token => {
                let body = serde_json::json!({"token": self.app.signer.guest_token(), "role": "viewer"});
                Reply::json(StatusCode::OK, body)
            }
            "export" => self.export(),
            _ => Reply::missing(),
        }
    }

    fn export(&self) -> Reply {
        let error = |status, text: &str| Reply::json(status, serde_json::json!({"error": text}));
        let page = || {
            let page = self.query.split('&').find_map(|p| p.strip_prefix("page=")?.parse().ok()).unwrap_or(1);
            let body = decoys::export(&self.app.signer, &self.policy.prefix, page);
            Reply::json(StatusCode::OK, body).slow()
        };
        if self.policy.secrets
            && let Some((signal, detail)) = decoy_key(self.app, self.visitor, self.headers)
        {
            return page().signal(signal, detail);
        }
        let token = header(self.headers, "authorization");
        let token = token.strip_prefix("Bearer ").or_else(|| token.strip_prefix("bearer ")).unwrap_or(token);
        match self.app.signer.check_token(token.trim()) {
            Token::Forged if self.policy.token => page().signal(Signal::ForgedToken, ""),
            Token::Ours => error(StatusCode::FORBIDDEN, "role admin required"),
            _ => error(StatusCode::UNAUTHORIZED, "token required").signal(Signal::Probe, ""),
        }
    }
}

/// The address as text or network, for the panel's block form.
pub fn parse_address(text: &str) -> Option<IpAddr> {
    text.trim().trim_end_matches("/64").trim_end_matches("/32").parse::<IpAddr>().ok().map(|ip| ip.to_canonical())
}
