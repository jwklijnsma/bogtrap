//! bogtrap-gate: decoys for AI attack agents, and the check that keeps caught ones out.

use std::{io::IsTerminal, io::Read, io::Write, net::SocketAddr, process::ExitCode, time::Duration};

use bogtrap_gate::{VERSION, admin, config, state, traps};

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        // For the container's health check: the image has no shell or curl.
        Some("healthcheck") => return if healthy() { ExitCode::SUCCESS } else { ExitCode::FAILURE },
        Some("--version") => {
            println!("{VERSION}");
            return ExitCode::SUCCESS;
        }
        Some(other) => {
            eprintln!("unknown command {other}; settings come from the environment, see the documentation");
            return ExitCode::FAILURE;
        }
        None => {}
    }
    let filter = tracing_subscriber::EnvFilter::try_from_env("BT_LOG").unwrap_or_else(|_| "info".into());
    tracing_subscriber::fmt()
        .with_ansi(std::io::stderr().is_terminal())
        .with_env_filter(filter)
        .with_target(false)
        .init();
    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn healthy() -> bool {
    let port = std::env::var("BT_LISTEN").ok().and_then(|l| l.parse::<SocketAddr>().ok()).map_or(7000, |a| a.port());
    let check = || -> std::io::Result<bool> {
        let address = SocketAddr::from(([127, 0, 0, 1], port));
        let mut s = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(3))?;
        s.set_read_timeout(Some(Duration::from_secs(3)))?;
        s.write_all(b"GET /healthz HTTP/1.0\r\n\r\n")?;
        let mut answer = String::new();
        s.read_to_string(&mut answer)?;
        Ok(answer.contains(" 200 "))
    };
    check().unwrap_or(false)
}

#[tokio::main]
async fn serve() -> Result<(), String> {
    let settings = config::Settings::from_env()?;
    let (listen, admin_listen) = (settings.listen, settings.admin_listen);
    let app = state::App::new(settings)?;

    let bind = |a: SocketAddr| async move { tokio::net::TcpListener::bind(a).await.map_err(|e| format!("{a}: {e}")) };
    let (public, private) = (bind(listen).await?, bind(admin_listen).await?);
    tracing::info!("decoys on {listen}; check, blocklist, metrics and admin API on {admin_listen}");

    let keeper = app.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let app = keeper.clone();
            let done = tokio::task::spawn_blocking(move || {
                app.visitors.sweep();
                app.visitors.save()
            });
            if let Ok(Err(e)) = done.await {
                tracing::error!("visitors.json: {e}");
            }
        }
    });

    let decoys = traps::router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let admin = admin::router(app.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let result = tokio::select! {
        r = axum::serve(public, decoys) => r.map_err(|e| e.to_string()),
        r = axum::serve(private, admin) => r.map_err(|e| e.to_string()),
        () = stop() => { tracing::info!("stopping"); Ok(()) }
    };
    app.visitors.save().map_err(|e| format!("visitors.json: {e}"))?;
    result
}

/// Slow answers are cut off.
async fn stop() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal handler");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}
