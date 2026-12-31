//! The admin API of the gate (gate/src/admin.rs), with its own types.

use bogtrap_gate::admin::{self, Shown};
use laravel::errors::Status;
use laravel::http::client::{self, PendingRequest, Response};
use laravel::prelude::*;
use serde::de::DeserializeOwned;

use crate::config::bogtrap::settings;
use crate::models::Setting;

/// The messages are meant for people.
#[derive(Debug, thiserror::Error, Status)]
pub enum GateError {
    #[error("The gate cannot be reached.")]
    #[status(503)]
    Unreachable,
    #[error("The gate does not accept BT_GATE_TOKEN: use the same value on both sides.")]
    #[status(503)]
    WrongToken,
    #[error("The gate does not know this address any more.")]
    #[status(404)]
    NotFound,
    #[error("The gate refused: {0}.")]
    #[status(422)]
    Refused(String),
    #[error("The gate sent an answer this version does not understand. Update both to the same version.")]
    #[status(502)]
    Version,
}

type Result<T> = std::result::Result<T, GateError>;

fn api() -> PendingRequest {
    let settings = settings();
    client::base_url(format!("{}/admin/v1", settings.gate_url.trim_end_matches('/')))
        .token(&settings.gate_token)
        .accept_json()
        .timeout(15.seconds())
}

async fn send(request: PendingRequest) -> Result<Response> {
    let response = request.send().await.map_err(|error| {
        tracing::warn!("gate: {error}");
        GateError::Unreachable
    })?;
    if response.successful() {
        return Ok(response);
    }
    Err(match response.status().as_u16() {
        401 => GateError::WrongToken,
        404 => GateError::NotFound,
        status => {
            let body: Option<serde_json::Value> = response.json().ok();
            let message = body.as_ref().and_then(|b| b["error"].as_str());
            GateError::Refused(message.map_or_else(|| format!("HTTP {status}"), str::to_string))
        }
    })
}

async fn read<T: DeserializeOwned>(request: PendingRequest) -> Result<T> {
    send(request).await?.json().map_err(|error| {
        tracing::error!("gate: {error}");
        GateError::Version
    })
}

pub async fn status() -> Result<admin::Status> {
    read(api().get("/status")).await
}

pub async fn visitors() -> Result<Vec<Shown>> {
    read(api().get("/visitors")).await
}

pub async fn visitor(id: &str) -> Result<Shown> {
    read(api().get("/visitors/{id}").url_parameters([("id", id)])).await
}

/// Lets somebody in again.
pub async fn forget(id: &str) -> Result<Shown> {
    read(api().delete("/visitors/{id}").url_parameters([("id", id)])).await
}

pub async fn block(block: &admin::Block) -> Result<Shown> {
    read(api().post("/blocks").json(block)).await
}

pub async fn test_alert() -> Result<()> {
    send(api().post("/alerts/test")).await.map(drop)
}

/// Sends the settings. The gate keeps them, so sending them again is harmless; the scheduler does
/// so every minute, for when the gate was down.
pub async fn send_policy() -> laravel::Result<()> {
    let policy = Setting::current().await?.policy();
    send(api().put("/policy").json(policy)).await?;
    Ok(())
}

/// Sends a change to the gate and redirects with `message`. When the gate is down the change is
/// saved all the same, and the message says so.
pub async fn applied(redirect: Redirect, message: &str) -> laravel::Result<Redirect> {
    match send_policy().await {
        Ok(()) => Ok(redirect.with("ok", message)),
        Err(error) => match error.downcast_ref::<GateError>() {
            Some(e) => Ok(redirect.with("warn", format!("{message} {e} It gets the change as soon as possible."))),
            None => Err(error),
        },
    }
}
