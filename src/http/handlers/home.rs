use laravel::auth::Auth;
use laravel::prelude::*;

use crate::config::bogtrap::settings;
use crate::http::handlers::{auth as sign_in, dashboard};
use crate::models::User;

/// The page for everybody. It says nothing about this installation: not the path of the decoys,
/// not which site it protects.
pub async fn index(auth: Auth<User>) -> laravel::Result<Response> {
    if auth.user().await?.is_some() {
        return Ok(redirect!(dashboard::index).into_response());
    }
    if !settings().public_page {
        return Ok(redirect!(sign_in::show_login).into_response());
    }
    Ok(view("home", ()).into_response())
}
