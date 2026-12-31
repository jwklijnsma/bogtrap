use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::SecurityHeaders;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::{Application, model};

use crate::http::middleware::{browser_hardening, share_page_data};
use crate::models::User;
use crate::routes;
use crate::services::gate::GateError;
use crate::services::sso;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_services(|app| {
            app.social().extend(sso::PROVIDER, |_| sso::Oidc);
        })
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).health("/up");
        })
        .with_middleware(|middleware, _| {
            // X-Forwarded-* only counts when a proxy on a private address sent it, so nobody can
            // fake the address that the sign-in limit and the audit log go by...
            middleware.trust_proxies([
                "10.0.0.0/8",
                "172.16.0.0/12",
                "192.168.0.0/16",
                "127.0.0.0/8",
                "::1/128",
                "fc00::/7",
            ]);
            middleware.trust_forwarded_headers(["X-Forwarded-For", "X-Forwarded-Proto"]);
            middleware.remove::<SecurityHeaders>().append(browser_hardening);
            middleware.web(|web| {
                web.append(share_page_data);
            });
        })
        .with_views(|views, _| {
            views.share("version", bogtrap_gate::VERSION);
            views.minijinja(|templates| {
                templates.add_filter("ago", time_ago);
                templates.add_filter("duration", duration);
                templates.add_filter("when", |s| format_time(s, "%Y-%m-%d %H:%M:%S"));
                templates.add_filter("day", |s| format_time(s, "%-d %b"));
            });
        })
        .with_errors(|errors, _| {
            // The gate is another program: say what is wrong with it instead of a blank 500...
            errors.dont_report::<GateError>();
            errors.render(|error: &GateError, request, status| {
                if request.method() != "GET" {
                    return Some(Redirect::back().with("warn", error.to_string()).into_response());
                }
                if matches!(error, GateError::NotFound) {
                    return Some((status, view("errors.missing", ())).into_response());
                }
                let page = view("errors.gate", data! { message => error.to_string() });
                Some((status, page).into_response())
            });
        })
}

pub fn create() -> Application {
    configure().create()
}

/// A time from the gate, in seconds since 1970.
fn time_ago(seconds: Option<i64>) -> String {
    match seconds.filter(|s| *s > 0).and_then(|s| Timestamp::from_second(s).ok()) {
        Some(time) => time.for_humans(),
        None => "never".into(),
    }
}

fn format_time(seconds: Option<i64>, format: &str) -> String {
    let time = seconds.and_then(|s| Timestamp::from_second(s).ok());
    time.map_or_else(String::new, |t| t.strftime(format).to_string())
}

fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        3600..86_400 => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
        _ => format!("{} d {} h", seconds / 86_400, seconds % 86_400 / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_short() {
        for (seconds, text) in [(0, "0 s"), (59, "59 s"), (185, "3 min"), (7_500, "2 h 5 min"), (180_000, "2 d 2 h")] {
            assert_eq!(duration(seconds), text);
        }
    }
}
