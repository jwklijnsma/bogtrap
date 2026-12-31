use bogtrap_gate::admin::Block;
use bogtrap_gate::net;
use bogtrap_gate::traps::parse_address;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;

use crate::models::{AuditLog, Setting};
use crate::services::gate;

#[laravel::query]
pub struct Search {
    #[default]
    q: String,
}

pub async fn index(Query(search): Query<Search>) -> laravel::Result<View> {
    let q = search.q.trim().to_lowercase();
    let all = gate::visitors().await?.into_iter().filter(|v| {
        let reasons = v.reasons.iter().any(|r| r.to_lowercase().contains(&q));
        q.is_empty() || reasons || v.visitor.address.contains(&q) || v.visitor.host.to_lowercase().contains(&q)
    });
    let (caught, suspects): (Vec<_>, Vec<_>) = all.partition(|v| v.visitor.caught_at.is_some());
    Ok(view("visitors.index", data! { caught, suspects, q => search.q }))
}

pub async fn show(Params(id): Params<String>) -> laravel::Result<View> {
    let shown = gate::visitor(&id).await?;
    Ok(view("visitors.show", data! { v => shown }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NewBlock {
    #[validate(required, max_length(64))]
    address: String,
    #[validate(between(1, 8760))]
    hours: u32,
    #[validate(max_length(200))]
    note: Option<String>,
}

pub async fn block(Valid(form): Valid<NewBlock>) -> laravel::Result<Redirect> {
    if parse_address(&form.address).is_none() {
        invalid!(address => "This is not an IP address.");
    }
    let block = Block { address: form.address, hours: form.hours, note: form.note.unwrap_or_default() };
    let shown = gate::block(&block).await?;
    AuditLog::write("address.blocked", &shown.visitor.address, &format!("{} hours", block.hours)).await?;
    Ok(redirect!(index).with("ok", format!("{} is blocked.", shown.visitor.address)))
}

/// Lets somebody in again. The next suspicious request counts from zero.
pub async fn release(Params(id): Params<String>) -> laravel::Result<Redirect> {
    let shown = gate::forget(&id).await?;
    AuditLog::write("address.released", &shown.visitor.address, "").await?;
    Ok(redirect!(index).with("ok", format!("{} may come in again.", shown.visitor.address)))
}

/// Lets somebody in and never looks again.
pub async fn allow(Params(id): Params<String>) -> laravel::Result<Redirect> {
    let address = gate::visitor(&id).await?.visitor.address;
    let mut setting = Setting::current().await?;
    let known = net::parse_list(&setting.allow).unwrap_or_default();
    if address.parse().is_ok_and(|ip| !net::contains(&known, ip)) || address.ends_with("/64") {
        let allow = format!("{}\n{address}", setting.allow).trim().to_string();
        update!(setting { allow }).await?;
    }
    gate::forget(&id).await?;
    AuditLog::write("address.allowed", &address, "").await?;
    gate::applied(redirect!(index), &format!("{address} is never blocked from now on.")).await
}
