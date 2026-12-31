use laravel::prelude::*;
use laravel::view::View;
use serde_json::json;

use crate::models::Setting;
use crate::services::gate;

#[laravel::auth::page(home)]
pub async fn index() -> laravel::Result<View> {
    let status = gate::status().await?;
    let latest: Vec<_> =
        gate::visitors().await?.into_iter().filter(|v| v.visitor.caught_at.is_some()).take(8).collect();
    let setting = Setting::current().await?;
    let days = chart(&status.days, laravel::now().timestamp().as_second());
    let most = status.days.iter().max().copied().unwrap_or(0);
    Ok(view("dashboard", data! { status, latest, setting, days, most }))
}

/// Bars in a drawing of 560 by 122. The last day is today, `now` in seconds since 1970.
fn chart(days: &[u32], now: i64) -> Vec<serde_json::Value> {
    let most = days.iter().max().copied().unwrap_or(0).max(1);
    days.iter()
        .enumerate()
        .map(|(n, count)| {
            let height = if *count == 0 { 2 } else { (count * 84 / most).max(6) };
            let day = now - (days.len() - 1 - n) as i64 * 24 * 3600;
            json!({ "x": n * 40 + 4, "y": 100 - height, "height": height, "count": count, "day": day })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_highest_day_fills_the_chart_and_an_empty_one_stays_visible() {
        let bars = super::chart(&[0, 5, 10], 1_800_000_000);
        let heights: Vec<_> = bars.iter().map(|b| b["height"].as_u64().unwrap()).collect();
        assert_eq!(heights, [2, 42, 84]);
    }
}
