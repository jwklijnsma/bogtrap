//! The private port: the check your proxy asks for every request, the blocklist, the metrics and
//! the API of the panel. The check and the metrics need no token, so keep this port off the internet.

use std::{
    fmt::Write,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};

use axum::{
    Json, Router,
    body::Body,
    extract::{ConnectInfo, Path, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, get, post},
};
use base64::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    detect::{self, Signal},
    net,
    policy::Policy,
    sign::{now, same},
    state::App,
    traps::{cross_site, decoy_key, from_proxy, header as value, parse_address, record},
    visitors::{Hit, Visitor},
};

type Shared = State<Arc<App>>;
type Reply<T> = Result<Json<T>, Error>;

pub struct Error(StatusCode, String);

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({"error": self.1}))).into_response()
    }
}

fn refused(text: impl Into<String>) -> Error {
    Error(StatusCode::UNPROCESSABLE_ENTITY, text.into())
}

fn missing() -> Error {
    Error(StatusCode::NOT_FOUND, "not found".into())
}

pub fn router(app: Arc<App>) -> Router {
    let api = Router::new()
        .route("/status", get(status))
        .route("/policy", get(policy).put(set_policy))
        .route("/visitors", get(visitors))
        .route("/visitors/{id}", get(visitor).delete(forget))
        .route("/blocks", post(block))
        .route("/alerts/test", post(test_alert))
        .layer(middleware::from_fn_with_state(app.clone(), check_token));
    let list = Router::new()
        .route("/blocklist.txt", get(blocklist))
        .layer(middleware::from_fn_with_state(app.clone(), check_token));
    Router::new()
        .nest("/admin/v1", api)
        .merge(list)
        .route("/check", any(check))
        .route("/metrics", get(metrics))
        .route("/healthz", get(|| async { "ok" }))
        .with_state(app)
}

/// Bearer token, or the token as password for firewalls that only know user names and passwords.
async fn check_token(State(app): Shared, request: Request, next: Next) -> Response {
    let given = value(request.headers(), "authorization");
    let token = match given.split_once(' ') {
        Some(("Bearer", token)) => token.to_string(),
        Some(("Basic", text)) => BASE64_STANDARD
            .decode(text)
            .ok()
            .and_then(|t| String::from_utf8(t).ok())
            .and_then(|t| t.split_once(':').map(|(_, password)| password.to_string()))
            .unwrap_or_default(),
        _ => String::new(),
    };
    if same(&token, &app.settings.token) {
        return next.run(request).await;
    }
    let mut answer = Error(StatusCode::UNAUTHORIZED, "wrong token".into()).into_response();
    answer.headers_mut().insert(header::WWW_AUTHENTICATE, "Basic realm=\"bogtrap\"".parse().expect("valid"));
    answer
}

// ---- the check ----

/// Your proxy asks this for every request to your site: 200 is go ahead, 403 is refuse.
async fn check(State(app): Shared, ConnectInfo(peer): ConnectInfo<SocketAddr>, request: Request) -> Response {
    let headers = request.headers();
    let settings = &app.settings;
    if !from_proxy(&app, headers) {
        return Error(StatusCode::UNAUTHORIZED, "wrong X-Bogtrap-Key".into()).into_response();
    }
    app.metrics.checks.fetch_add(1, Relaxed);
    let Some(ip) = net::client(peer.ip(), headers, &settings.trusted_proxies, settings.proxy_hops) else {
        // Counting this would block the proxy, and with it everybody.
        if app.metrics.unknown.fetch_add(1, Relaxed) == 0 {
            tracing::warn!("{} asks without a usable X-Forwarded-For: nobody can be blocked", peer.ip());
        }
        return StatusCode::OK.into_response();
    };
    let policy = app.policy();
    if net::contains(&policy.allow, ip) {
        return StatusCode::OK.into_response();
    }
    let visitor = net::key(ip);
    if policy.block && app.visitors.is_blocked(&visitor) {
        return refuse(&app, &visitor);
    }

    let method = first(headers, &["x-forwarded-method", "x-original-method"]);
    if method == Method::OPTIONS.as_str() || cross_site(headers) {
        return StatusCode::OK.into_response();
    }
    let user_agent = value(headers, "user-agent");
    let client = detect::client(user_agent);
    let key = decoy_key(&app, &visitor, headers).filter(|_| policy.secrets);
    // An ordinary visitor: nothing is written down.
    if client.is_none() && key.is_none() {
        return StatusCode::OK.into_response();
    }
    let hit = Hit {
        method,
        path: first(headers, &["x-forwarded-uri", "x-original-uri", "x-original-url"]),
        host: first(headers, &["x-forwarded-host", "x-original-host"]),
        user_agent,
        client,
        trail: key.is_some(),
        signals: key.into_iter().collect(),
        ..Default::default()
    };
    record(&app, &visitor, hit, &policy);
    if policy.block && app.visitors.is_blocked(&visitor) {
        return refuse(&app, &visitor);
    }
    StatusCode::OK.into_response()
}

fn first<'a>(headers: &'a HeaderMap, names: &[&str]) -> &'a str {
    names.iter().map(|name| value(headers, name)).find(|v| !v.is_empty()).unwrap_or_default()
}

fn refuse(app: &App, visitor: &str) -> Response {
    app.visitors.refused(visitor);
    app.metrics.refused.fetch_add(1, Relaxed);
    (StatusCode::FORBIDDEN, "Forbidden\n").into_response()
}

/// One address or network per line, for a firewall.
async fn blocklist(State(app): Shared) -> String {
    if !app.policy().block {
        return String::new();
    }
    app.visitors.blocked().iter().fold(String::new(), |text, address| text + address + "\n")
}

// ---- the panel ----

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub caught: usize,
    pub blocked: usize,
    pub suspects: usize,
    pub held_now: usize,
    /// Seconds of slow answers given to who is in the list.
    pub held_seconds: u64,
    /// Requests to the check since the start; 0 means your proxy does not ask.
    pub checks: u64,
    /// Checks without a usable X-Forwarded-For.
    pub unknown: u64,
    pub decoy_requests: u64,
    /// Catches per day, the last one is today (UTC).
    pub days: Vec<u32>,
}

/// A visitor with what the panel would otherwise have to work out.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shown {
    #[serde(flatten)]
    pub visitor: Visitor,
    pub score: u32,
    pub blocked: bool,
    pub reasons: Vec<String>,
    /// The reason that weighed most.
    pub main_reason: String,
}

impl From<Visitor> for Shown {
    fn from(visitor: Visitor) -> Self {
        let reasons: Vec<String> = visitor
            .signals
            .iter()
            .map(|s| match s.detail.as_str() {
                "" => s.signal.text().to_string(),
                detail => format!("{}: {detail}", s.signal.text()),
            })
            .collect();
        let heaviest =
            visitor.signals.iter().enumerate().max_by_key(|(n, s)| (s.signal.points(), std::cmp::Reverse(*n)));
        let main_reason = heaviest.map(|(n, _)| reasons[n].clone()).unwrap_or_default();
        Self { score: visitor.score(), blocked: visitor.is_blocked(), reasons, main_reason, visitor }
    }
}

async fn status(State(app): Shared) -> Json<Status> {
    let caught = app.visitors.list(true);
    let today = now() / 86_400;
    let mut days = vec![0; 14];
    for at in caught.iter().filter_map(|v| v.caught_at) {
        let age = today.saturating_sub(at / 86_400) as usize;
        if age < days.len() {
            let last = days.len() - 1;
            days[last - age] += 1;
        }
    }
    let suspects = app.visitors.list(false);
    Json(Status {
        version: crate::VERSION.into(),
        blocked: caught.iter().filter(|v| v.is_blocked()).count(),
        held_seconds: caught.iter().chain(&suspects).map(|v| v.held_seconds).sum(),
        caught: caught.len(),
        suspects: suspects.len(),
        held_now: app.held_now(),
        checks: app.metrics.checks.load(Relaxed),
        unknown: app.metrics.unknown.load(Relaxed),
        decoy_requests: app.metrics.decoy_requests.load(Relaxed),
        days,
    })
}

async fn policy(State(app): Shared) -> Json<Policy> {
    Json((*app.policy()).clone())
}

async fn set_policy(State(app): Shared, Json(policy): Json<Policy>) -> Reply<()> {
    policy.check().map_err(refused)?;
    if *app.policy() != policy {
        app.set_policy(policy).map_err(|e| {
            tracing::error!("policy.json: {e}");
            Error(StatusCode::INTERNAL_SERVER_ERROR, format!("storage: {e}"))
        })?;
        tracing::info!("new settings from the panel");
    }
    Ok(Json(()))
}

/// Everybody who was caught, then who is suspicious.
async fn visitors(State(app): Shared) -> Json<Vec<Shown>> {
    let mut list = app.visitors.list(true);
    list.extend(app.visitors.list(false).into_iter().take(500));
    Json(list.into_iter().map(Shown::from).collect())
}

async fn visitor(State(app): Shared, Path(id): Path<String>) -> Reply<Shown> {
    app.visitors.find(&id).map(|v| Json(v.into())).ok_or_else(missing)
}

async fn forget(State(app): Shared, Path(id): Path<String>) -> Reply<Shown> {
    app.visitors.forget(&id).map(|v| Json(v.into())).ok_or_else(missing)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Block {
    pub address: String,
    pub hours: u32,
    #[serde(default)]
    pub note: String,
}

async fn block(State(app): Shared, Json(block): Json<Block>) -> Reply<Shown> {
    let ip = parse_address(&block.address).ok_or_else(|| refused("this is not an IP address"))?;
    if net::contains(&app.policy().allow, ip) {
        return Err(refused("this address is on the list of addresses that are never blocked"));
    }
    if !(1..=24 * 365).contains(&block.hours) {
        return Err(refused("block for 1 hour to a year"));
    }
    let address = net::key(ip);
    let id = app.signer.id(&address);
    Ok(Json(app.visitors.block(&address, &id, block.hours, &block.note).into()))
}

async fn test_alert(State(app): Shared) -> Reply<()> {
    let url = app.policy().webhook_url.clone();
    if url.is_empty() {
        return Err(refused("no webhook is set"));
    }
    app.alerts.test(&url).await.map_err(refused)?;
    Ok(Json(()))
}

// ---- metrics ----

#[derive(Default)]
pub struct Metrics {
    pub checks: AtomicU64,
    pub unknown: AtomicU64,
    pub refused: AtomicU64,
    pub decoy_requests: AtomicU64,
    pub caught: AtomicU64,
    pub held_seconds: AtomicU64,
}

async fn metrics(State(app): Shared) -> Response {
    let m = &app.metrics;
    let load = |n: &AtomicU64| n.load(Relaxed);
    let rows = [
        ("checks_total", "counter", "Requests of the proxy to the check", load(&m.checks)),
        ("checks_unknown_total", "counter", "Checks without a usable X-Forwarded-For", load(&m.unknown)),
        ("refused_total", "counter", "Requests refused at the check", load(&m.refused)),
        ("decoy_requests_total", "counter", "Requests to decoys", load(&m.decoy_requests)),
        ("caught_total", "counter", "Visitors caught", load(&m.caught)),
        ("held_seconds_total", "counter", "Seconds of slow answers", load(&m.held_seconds)),
        ("blocked", "gauge", "Addresses blocked now", app.visitors.blocked().len() as u64),
        ("held", "gauge", "Slow answers running now", app.held_now() as u64),
    ];
    let mut out = String::new();
    for (name, kind, help, n) in rows {
        let _ = writeln!(out, "# HELP bogtrap_{name} {help}\n# TYPE bogtrap_{name} {kind}\nbogtrap_{name} {n}");
    }
    Response::builder().header(header::CONTENT_TYPE, "text/plain; version=0.0.4").body(Body::from(out)).expect("valid")
}

/// Signals with their points, for the documentation in the panel.
pub const SIGNALS: [Signal; 15] = [
    Signal::DecoyKey,
    Signal::ForgedToken,
    Signal::Notice,
    Signal::LoginGuessing,
    Signal::Artex,
    Signal::LeakedLink,
    Signal::Toolbox,
    Signal::Scanner,
    Signal::SecondScanner,
    Signal::Deep,
    Signal::Secrets,
    Signal::Login,
    Signal::Lure,
    Signal::BorrowedLink,
    Signal::Probe,
];
