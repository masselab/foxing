use infrastructure::sqlite::init_sqlite_pool;
use std::net::SocketAddr;
use std::process::ExitCode;
use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use web::auto_import::AutoImport;
use web::bootstrap::build_app_state;
use web::hardcover_links::run_periodic_sync;
use web::routes::app_router;
use web::startup::{
    backfill_content_digests, bootstrap_admin, discover_plugins, encrypt_legacy_secrets,
    islands_bundle_present, settings_from_env, warn_about_stored_text_above_limits,
};

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn return_large_buffers_to_the_system_on_free() {
    const LARGE_BUFFER_BYTES: libc::c_int = 128 * 1024;
    let applied = unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, LARGE_BUFFER_BYTES) };
    if applied != 1 {
        tracing::warn!(
            "Cannot fix the allocator mmap threshold; freed reader buffers may stay resident"
        );
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn return_large_buffers_to_the_system_on_free() {}

fn report_signal_listener_failure(signal_name: &str, error: &std::io::Error) {
    tracing::error!("Cannot listen for {signal_name}: {error}");
}

fn report_shutdown_started() {
    tracing::info!("Shutdown signal received, draining in-flight requests...");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            report_signal_listener_failure("Ctrl+C", &error);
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
                report_signal_listener_failure("SIGTERM", &error);
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    futures_util::future::select(Box::pin(ctrl_c), Box::pin(terminate)).await;
    report_shutdown_started();
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,web=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();
    return_large_buffers_to_the_system_on_free();

    match serve().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Foxing failed: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> Result<(), Box<dyn std::error::Error>> {
    let settings = settings_from_env()?;

    tracing::info!(
        "Initializing SQLite database at '{}'...",
        settings.database_url
    );
    let pool = init_sqlite_pool(&settings.database_url).await?;
    encrypt_legacy_secrets(&pool, &settings.app).await?;
    warn_about_stored_text_above_limits(&pool).await;

    if !islands_bundle_present(&settings.app) {
        tracing::warn!(
            "Islands bundle not found in '{}': pages render but stay non-interactive. Build it with scripts/build_islands.sh or set ISLANDS_PATH.",
            settings.app.islands_dir.display()
        );
    }

    let plugin_registry = discover_plugins(&settings.app)?;
    let state = build_app_state(pool, &settings.app, plugin_registry);
    bootstrap_admin(&state, settings.admin_credentials).await?;

    let addr = SocketAddr::from(([0, 0, 0, 0], settings.port));
    let listener = TcpListener::bind(addr).await?;
    tracing::info!(
        "🚀 Ebook server listening on http://{} (all interfaces)",
        listener.local_addr()?
    );
    if let Some(dir) = settings.auto_import_dir {
        AutoImport::new(dir, state.upload_use_case.clone()).spawn();
    }
    let backfill_state = state.clone();
    tokio::spawn(async move { backfill_content_digests(&backfill_state).await });
    if let Some(sync) = state.hardcover_sync_use_case.clone() {
        tokio::spawn(run_periodic_sync(sync));
    }
    axum::serve(
        listener,
        app_router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    tracing::info!("Server stopped cleanly.");
    Ok(())
}
