use application::PluginRegistry;
use infrastructure::plugins::discover_external_plugins;
use infrastructure::sqlite::init_sqlite_pool;
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use web::bootstrap::{build_app_state, AppConfig, DeliveryBackend};
use web::routes::app_router;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,web=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let db_url = env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://library.db?mode=rwc".to_string());
    let library_dir = env::var("LIBRARY_PATH").unwrap_or_else(|_| "./library".to_string());
    let plugins_dir = env::var("PLUGINS_PATH").unwrap_or_else(|_| "./plugins".to_string());
    let port: u16 = env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);

    tracing::info!("Initializing SQLite database at '{}'...", db_url);
    let pool = init_sqlite_pool(&db_url).await?;

    tracing::info!("Discovering external plugins in '{}'...", plugins_dir);
    let plugin_registry = PluginRegistry::new();
    let external_plugins = discover_external_plugins(std::path::Path::new(&plugins_dir))?;
    if external_plugins.is_empty() {
        tracing::info!("No external plugins found in '{}'.", plugins_dir);
    }
    for plugin in external_plugins {
        tracing::info!("Loaded external plugin: {} ({})", plugin.id(), plugin.metadata().name);
        plugin_registry.register_preprocessor(plugin);
    }

    let config = AppConfig {
        library_dir: PathBuf::from(&library_dir),
        plugins_dir: PathBuf::from(&plugins_dir),
        delivery: DeliveryBackend::SmtpWithLocalSpool,
    };
    let state = build_app_state(pool, &config, plugin_registry);

    let app = app_router(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    tracing::info!("🚀 Ebook server running on http://127.0.0.1:{}", port);
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
