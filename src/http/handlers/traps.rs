use bogtrap_gate::admin::SIGNALS;
use bogtrap_gate::detect::CAUGHT;
use laravel::model::update;
use laravel::prelude::*;
use laravel::view::View;
use serde_json::json;

use crate::models::{AuditLog, Setting};
use crate::services::gate;

pub async fn index() -> laravel::Result<View> {
    let setting = Setting::current().await?;
    let signals: Vec<_> = SIGNALS.iter().map(|s| json!({ "text": s.text(), "points": s.points() })).collect();
    Ok(view("traps", data! { setting, signals, caught => CAUGHT }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Traps {
    #[serde(default)]
    folders: bool,
    #[serde(default)]
    secrets: bool,
    #[serde(default)]
    token: bool,
    #[serde(default)]
    notice: bool,
    #[serde(default)]
    login: bool,
}

pub async fn save(Valid(form): Valid<Traps>) -> laravel::Result<Redirect> {
    let mut setting = Setting::current().await?;
    let on = [
        ("folders", form.folders),
        ("secrets", form.secrets),
        ("token", form.token),
        ("notice", form.notice),
        ("login", form.login),
    ];
    let on: Vec<_> = on.iter().filter(|(_, on)| *on).map(|(name, _)| *name).collect();
    update!(setting {
        folders: form.folders,
        secrets: form.secrets,
        token: form.token,
        notice: form.notice,
        login: form.login,
    })
    .await?;
    AuditLog::write("traps.updated", "", &format!("on: {}", on.join(", "))).await?;
    gate::applied(redirect!(index), "Traps saved.").await
}
