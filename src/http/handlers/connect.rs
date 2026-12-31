use laravel::prelude::*;
use laravel::view::View;

use crate::models::Setting;
use crate::services::gate;

/// What to put in the proxy and on the site, with the path of this installation filled in.
pub async fn index() -> laravel::Result<View> {
    let setting = Setting::current().await?;
    // The page is useful without the gate too...
    let status = gate::status().await.ok();
    Ok(view("connect", data! { prefix => setting.prefix, status }))
}
