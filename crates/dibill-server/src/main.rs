//! `dibill-server`: reads `DATABASE_URL` (PostgreSQL), `DIBILL_BIND`
//! (default `127.0.0.1:8080`), `DIBILL_MIN_CLIENT` (ADR 0012) and the optional `RECEIPT_*` provider settings
//! ([`dibill_server::Receipts::from_env`]) and `AUTH_*` sign-in settings
//! ([`dibill_server::Accounts::from_env`]), migrates the database and serves the API.
//! TLS is terminated in front of it (reverse proxy or platform).

use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is not set")?;
    let bind = std::env::var("DIBILL_BIND").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());

    let receipts = dibill_server::Receipts::from_env()?;
    if let Some(model) = receipts.model() {
        tracing::info!(%model, "receipt scanning on");
    } else {
        tracing::info!("receipt scanning off (RECEIPT_API_BASE/KEY/MODEL not set)");
    }
    let accounts = dibill_server::Accounts::from_env()?;
    tracing::info!(on = accounts.enabled(), "sign-in with an emailed code");
    let min_client = dibill_server::min_client_from_env()?;
    let db = dibill_server::pool(url.parse()?, 10)?;
    dibill_server::migrate(&db).await?;
    let listener = TcpListener::bind(&bind).await?;
    tracing::info!(%bind, version = env!("CARGO_PKG_VERSION"), "dibill-server listening");
    axum::serve(
        listener,
        dibill_server::app(
            db,
            receipts,
            dibill_server::Site::from_env(),
            accounts,
            min_client,
        ),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    Ok(())
}

/// Ctrl-C locally, SIGTERM from `docker stop` / systemd.
async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = term => {},
    }
    tracing::info!("shutting down");
}
