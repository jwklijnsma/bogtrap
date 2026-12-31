use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// A fresh application for each test, with an empty database.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("CACHE_STORE", "memory"),
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite://storage/app/testing.sqlite?mode=rwc"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "memory"),
            ("BT_GATE_URL", "http://gate.test:7001"),
            ("BT_GATE_TOKEN", "test-token-0123456789abcdef"),
            ("BT_REQUIRE_2FA", "false"),
        ])
        .refresh_database()
}
