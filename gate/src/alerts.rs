//! A message for every catch.

use std::{sync::Arc, time::Duration};

use serde_json::json;

use crate::{state::App, visitors::Visitor};

pub struct Alerts(reqwest::Client);

impl Alerts {
    pub fn new() -> Result<Self, String> {
        reqwest::Client::builder()
            .user_agent(concat!("bogtrap/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map(Self)
            .map_err(|e| e.to_string())
    }

    /// `text` is what Slack and Mattermost show, `content` what Discord shows.
    async fn send(&self, url: &str, event: &str, text: &str, visitor: Option<&Visitor>) -> Result<(), String> {
        let body = json!({
            "event": event,
            "text": text,
            "content": text,
            "address": visitor.map(|v| &v.address),
            "host": visitor.map(|v| &v.host),
            "score": visitor.map(Visitor::score),
            "signals": visitor.map(|v| v.signals.iter().map(|s| s.signal).collect::<Vec<_>>()),
            "blocked_until": visitor.and_then(|v| v.blocked_until),
        });
        // Never the address of the webhook in a message: it is as good as a password.
        let answer = self.0.post(url).json(&body).send().await.map_err(|e| e.without_url().to_string())?;
        if answer.status().is_success() {
            return Ok(());
        }
        Err(format!("the webhook answered {}", answer.status()))
    }

    pub async fn test(&self, url: &str) -> Result<(), String> {
        self.send(url, "test", "Bogtrap: this is a test. Alerts for catches arrive here.", None).await
    }
}

/// In the background: whoever is caught does not notice.
pub fn caught(app: &Arc<App>, visitor: Visitor) {
    let what: Vec<_> = visitor.signals.iter().map(|s| s.signal.text()).collect();
    tracing::warn!(address = visitor.address, host = visitor.host, "caught: {}", what.join("; "));
    let url = app.policy().webhook_url.clone();
    if url.is_empty() {
        return;
    }
    let app = app.clone();
    tokio::spawn(async move {
        let state = if visitor.is_blocked() { "blocked" } else { "not blocked" };
        let on = if visitor.host.is_empty() { String::new() } else { format!(" on {}", visitor.host) };
        let text = format!("Bogtrap caught {}{on} ({state}): {}.", visitor.address, what.join("; "));
        for wait in [0, 5, 30] {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            match app.alerts.send(&url, "caught", &text, Some(&visitor)).await {
                Ok(()) => return,
                Err(e) => tracing::warn!("alert: {e}"),
            }
        }
    });
}
