use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{account, audit, auth, connect, dashboard, home, settings, sso, traps, users, visitors};
use crate::http::middleware::{admins_only, check_account, operators_only};

pub fn routes(route: &mut Router) {
    route.get("/", home::index);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::show_login);
        route.post("/login", auth::login);
        route.get("/two-factor", auth::show_challenge);
        route.post("/two-factor", auth::challenge);
        route.get("/auth/login", sso::redirect);
        route.get("/auth/callback", sso::callback);
    });

    route.middleware((Authenticate, check_account)).group(|route| {
        route.post("/logout", auth::logout);
        route.get("/account", account::show);
        route.put("/account/password", account::update_password);
        route.post("/account/two-factor", account::enable_two_factor);
        route.post("/account/two-factor/confirm", account::confirm_two_factor);
        route.delete("/account/two-factor", account::disable_two_factor);

        // Everyone who is signed in may look...
        route.get("/dashboard", dashboard::index);
        route.get("/visitors", visitors::index);
        route.get("/visitors/{id}", visitors::show);
        route.get("/traps", traps::index);
        route.get("/connect", connect::index);

        // Operators and administrators change things...
        route.middleware(operators_only).group(|route| {
            route.post("/visitors", visitors::block);
            route.delete("/visitors/{id}", visitors::release);
            route.post("/visitors/{id}/allow", visitors::allow);
            route.put("/traps", traps::save);
            route.get("/settings", settings::edit);
            route.put("/settings", settings::save);
            route.post("/settings/alert", settings::test_alert);
        });

        // Administrators manage people...
        route.middleware(admins_only).group(|route| {
            route.get("/users", users::index);
            route.get("/users/create", users::create);
            route.post("/users", users::store);
            route.get("/users/{user}/edit", users::edit);
            route.put("/users/{user}", users::update);
            route.post("/users/{user}/reset-two-factor", users::reset_two_factor);
            route.delete("/users/{user}", users::destroy);
            route.get("/audit", audit::index);
        });
    });
}
