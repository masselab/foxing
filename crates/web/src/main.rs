use infrastructure::sqlite::init_sqlite_pool;
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use web::bootstrap::build_app_state;
use web::routes::app_router;
use web::startup::{bootstrap_admin, discover_plugins, encrypt_legacy_secrets, settings_from_env};

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!("Cannot listen for Ctrl+C: {error}");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!("Cannot listen for SIGTERM: {error}");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Shutdown signal received, draining in-flight requests...");
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,web=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let settings = settings_from_env()?;

    tracing::info!("Initializing SQLite database at '{}'...", settings.database_url);
    let pool = init_sqlite_pool(&settings.database_url).await?;
    encrypt_legacy_secrets(&pool, &settings.app).await?;

    let plugin_registry = discover_plugins(&settings.app)?;
    let state = build_app_state(pool, &settings.app, plugin_registry);
    bootstrap_admin(&state, settings.admin_credentials).await?;

    let addr = SocketAddr::from(([0, 0, 0, 0], settings.port));
    tracing::info!("🚀 Ebook server listening on http://{addr} (all interfaces)");
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app_router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("Server stopped cleanly.");
    Ok(())
}
