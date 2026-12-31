use bogtrap_gate::net;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;

use crate::models::{AuditLog, Setting};
use crate::services::gate;

pub async fn edit() -> laravel::Result<View> {
    let setting = Setting::current().await?;
    let webhook = setting.webhook_url.is_some();
    Ok(view("settings", data! { setting, webhook }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Form {
    #[validate(
        required,
        regex(r"\A[a-z0-9][a-z0-9-]{2,39}\z").message("Use 3 to 40 lower case letters, digits and dashes.")
    )]
    prefix: String,
    #[serde(default)]
    block: bool,
    #[validate(between(1, 8760))]
    block_hours: u32,
    #[validate(between(0, 300))]
    drip_seconds: u32,
    #[validate(max_length(10000))]
    allow: Option<String>,
    #[validate(max_length(1000))]
    webhook_url: Option<String>,
    #[serde(default)]
    webhook_off: bool,
}

pub async fn save(Valid(form): Valid<Form>) -> laravel::Result<Redirect> {
    let allow = form.allow.unwrap_or_default().trim().replace('\r', "");
    if let Err(bad) = net::parse_list(&allow) {
        invalid!(allow => format!("{bad} is not an address or network."));
    }
    let webhook = form.webhook_url.map(|url| url.trim().to_string()).filter(|url| !url.is_empty());
    if webhook.as_ref().is_some_and(|url| !url.starts_with("https://") && !url.starts_with("http://")) {
        invalid!(webhook_url => "The webhook starts with https:// or http://.");
    }
    let mut setting = Setting::current().await?;
    update!(setting {
        prefix: form.prefix,
        block: form.block,
        block_hours: form.block_hours,
        drip_seconds: form.drip_seconds,
        allow,
    })
    .await?;
    if form.webhook_off {
        update!(setting { webhook_url: None }).await?;
    } else if let Some(url) = webhook {
        update!(setting { webhook_url: Some(url) }).await?;
    }
    let details = if setting.block { format!("block for {} hours", setting.block_hours) } else { "watch only".into() };
    AuditLog::write("settings.updated", "", &details).await?;
    gate::applied(redirect!(edit), "Settings saved.").await
}

pub async fn test_alert() -> laravel::Result<Redirect> {
    gate::test_alert().await?;
    Ok(redirect!(edit).with("ok", "The test message was sent."))
}
