//! What the panel shows of the gate and what it sends to it.

use app::models::{AuditLog, Setting, User};
use bogtrap_gate::admin::{Block, Shown};
use bogtrap_gate::detect::Signal;
use bogtrap_gate::policy::Policy;
use bogtrap_gate::visitors::{Seen, Step, Visitor};
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::Value;

const ID: &str = "0123456789ab";

fn attacker() -> Value {
    let visitor = Visitor {
        id: ID.into(),
        address: "203.0.113.7".into(),
        host: "shop.example.net".into(),
        agents: vec!["<script>alert(1)</script>".into()],
        tools: vec!["ARTEX".into()],
        signals: vec![Seen { signal: Signal::Artex, detail: String::new(), at: 1_800_000_000 }],
        trail: vec![Step { at: 1_800_000_000, method: "GET".into(), path: "/ops-archive/?q=<b>".into() }],
        first_at: 1_800_000_000,
        last_at: 1_800_000_000,
        caught_at: Some(1_800_000_000),
        blocked_until: Some(4_000_000_000),
        ..Default::default()
    };
    serde_json::to_value(Shown::from(visitor)).unwrap()
}

fn gate() -> client::HttpFake {
    let days = [0; 14];
    let status = json!({
        "version": "1", "caught": 1, "blocked": 1, "suspects": 0, "held_now": 0, "held_seconds": 7500,
        "checks": 10, "unknown": 0, "decoy_requests": 5, "days": days,
    });
    client::fake()
        .with("gate.test*/status", status)
        .with("gate.test*/visitors", json!([attacker()]))
        .with("gate.test*/visitors/*", attacker())
        .with("gate.test*/blocks", attacker())
        .with("gate.test*", json!(null))
}

fn policy(request: &client::Request) -> Option<Policy> {
    request.url().ends_with("/admin/v1/policy").then(|| request.json::<Policy>().ok()).flatten()
}

#[laravel::test]
async fn the_page_for_everybody(app: Application) -> laravel::Result<()> {
    app.get("/").await.assert_ok().assert_see("Let the attack bot dig").assert_dont_see("ops-archive");
    let user = User::factory().create().await?;
    app.get("/").acting_as(&user).await.assert_redirect_to("/dashboard");
    Ok(())
}

fn private() -> Application {
    app::testing::configure().with_env("BT_PUBLIC_PAGE", "false").create()
}

#[laravel::test(app = private)]
async fn the_page_can_be_off(app: Application) {
    app.get("/").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn catches_are_shown_and_what_attackers_send_is_only_text(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _gate = gate();
    app.get("/dashboard").acting_as(&user).await.assert_ok().assert_see("203.0.113.7").assert_see("2 h 5 min");
    app.get("/visitors").acting_as(&user).await.assert_ok().assert_see("Calls itself ARTEX");
    app.get("/visitors?q=nobody").acting_as(&user).await.assert_ok().assert_dont_see("203.0.113.7");
    let page = app.get(format!("/visitors/{ID}")).acting_as(&user).await;
    page.assert_ok().assert_see("Blocked").assert_dont_see_html("<script>alert(1)").assert_dont_see_html("q=<b>");
    for path in ["/connect", "/settings"] {
        app.get(path).acting_as(&user).await.assert_ok().assert_see("ops-archive");
    }
    Ok(())
}

#[laravel::test]
async fn settings_go_to_the_gate(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = gate();
    let hook = "https://hooks.example.net/secret-part";
    app.put("/settings")
        .acting_as(&user)
        .form([
            ("prefix", "finance-export"),
            ("block_hours", "48"),
            ("drip_seconds", "30"),
            ("allow", "192.168.1.0/24\r\n203.0.113.9"),
            ("webhook_url", hook),
        ])
        .await
        .assert_redirect_to("/settings")
        .assert_session_present("ok");
    http.assert_sent(|request| {
        policy(request).is_some_and(|p| {
            p.prefix == "finance-export"
                && !p.block
                && p.block_hours == 48
                && p.allow.len() == 2
                && p.webhook_url == hook
        })
    });
    // The webhook is as good as a password: it is not shown again.
    app.get("/settings").acting_as(&user).await.assert_ok().assert_dont_see("secret-part");
    Ok(())
}

#[laravel::test]
async fn wrong_settings_are_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _gate = gate();
    let good = [("prefix", "abc"), ("block_hours", "1"), ("drip_seconds", "0"), ("allow", ""), ("webhook_url", "")];
    for (field, value) in [
        ("prefix", "a/b"),
        ("block_hours", "0"),
        ("drip_seconds", "301"),
        ("allow", "192.168.1.0/99"),
        ("webhook_url", "file:///etc/passwd"),
    ] {
        let form: Vec<_> = good.iter().map(|(f, v)| (*f, if *f == field { value } else { *v })).collect();
        app.put("/settings").acting_as(&user).form(form).await.assert_invalid(&[field]);
    }
    assert_eq!(Setting::current().await?.prefix, "ops-archive");
    Ok(())
}

#[laravel::test]
async fn a_change_is_kept_when_the_gate_is_down(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = client::fake().with("*", client::failed_connection());
    app.put("/traps")
        .acting_as(&user)
        .form([("folders", "true")])
        .await
        .assert_redirect_to("/traps")
        .assert_session_where("warn", |text: String| text.contains("cannot be reached"));
    let setting = Setting::current().await?;
    assert!(setting.folders && !setting.secrets);
    app.get("/dashboard").acting_as(&user).await.assert_status(503).assert_see("The gate cannot be reached.");
    app.get("/connect").acting_as(&user).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn blocking_releasing_and_allowing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = gate();
    app.post("/visitors")
        .acting_as(&user)
        .form([("address", "nonsense"), ("hours", "2")])
        .await
        .assert_invalid(&["address"]);
    app.post("/visitors")
        .acting_as(&user)
        .form([("address", "203.0.113.7"), ("hours", "2")])
        .await
        .assert_redirect_to("/visitors");
    http.assert_sent(|r| r.url().ends_with("/blocks") && r.json::<Block>().is_ok_and(|b| b.hours == 2));
    app.delete(format!("/visitors/{ID}")).acting_as(&user).await.assert_redirect_to("/visitors");
    app.post(format!("/visitors/{ID}/allow")).acting_as(&user).await.assert_redirect_to("/visitors");
    assert_eq!(Setting::current().await?.allow, "203.0.113.7");
    http.assert_sent(|r| policy(r).is_some_and(|p| p.allow.len() == 1));
    let actions: Vec<_> =
        AuditLog::query().order_by(AuditLog::id).get().await?.iter().map(|l| l.action.clone()).collect();
    assert_eq!(actions, ["address.blocked", "address.released", "address.allowed"]);
    Ok(())
}
