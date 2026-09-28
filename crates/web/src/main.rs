use application::{AdminBootstrapOutcome, PluginRegistry};
use infrastructure::crypto::{AppSecret, SecretCipher};
use infrastructure::plugins::discover_external_plugins;
use infrastructure::sqlite::{init_sqlite_pool, SqliteSmtpConfigRepository};
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use web::bootstrap::{build_app_state, AppConfig, DeliveryBackend};
use web::routes::app_router;
use web::security::SecurityConfig;

fn env_flag(name: &str) -> Result<bool, String> {
    match env::var(name) {
        Err(_) => Ok(false),
        Ok(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" | "" => Ok(false),
            other => Err(format!("{name} must be a boolean, got '{other}'")),
        },
    }
}

fn load_app_secret(library_dir: &str) -> Result<AppSecret, Box<dyn std::error::Error>> {
    if let Ok(passphrase) = env::var("APP_SECRET") {
        return Ok(AppSecret::from_passphrase(&passphrase)?);
    }
    let secret_path = PathBuf::from(library_dir).join(".app_secret");
    tracing::warn!(
        "APP_SECRET is not set; using the persisted secret at '{}'",
        secret_path.display()
    );
    Ok(AppSecret::load_or_create(&secret_path)?)
}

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

    let db_url = env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://library.db?mode=rwc".to_string());
    let library_dir = env::var("LIBRARY_PATH").unwrap_or_else(|_| "./library".to_string());
    let plugins_dir = env::var("PLUGINS_PATH").unwrap_or_else(|_| "./plugins".to_string());
    let port: u16 = match env::var("PORT") {
        Ok(raw) => raw.trim().parse().map_err(|e| format!("PORT must be a port number: {e}"))?,
        Err(_) => 3000,
    };

    let security = SecurityConfig {
        allow_plugin_upload: env_flag("ALLOW_PLUGIN_UPLOAD")?,
        import_root: env::var("IMPORT_ROOT")
            .ok()
            .filter(|root| !root.trim().is_empty())
            .map(PathBuf::from),
        secure_cookies: env_flag("COOKIE_SECURE")?,
        ..SecurityConfig::default()
    };
    let app_secret = load_app_secret(&library_dir)?;

    tracing::info!("Initializing SQLite database at '{}'...", db_url);
    let pool = init_sqlite_pool(&db_url).await?;

    let migrated = SqliteSmtpConfigRepository::new(
        pool.clone(),
        SecretCipher::new(&app_secret, "smtp-password"),
    )
    .encrypt_legacy_plaintext_passwords()
    .await?;
    if migrated > 0 {
        tracing::info!("Encrypted {migrated} legacy plaintext SMTP password(s) at rest.");
    }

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
        security,
        app_secret,
    };
    let state = build_app_state(pool, &config, plugin_registry);

    match (env::var("ADMIN_USERNAME"), env::var("ADMIN_PASSWORD")) {
        (Ok(username), Ok(password)) => {
            match state.bootstrap_admin_use_case.execute(&username, &password).await? {
                AdminBootstrapOutcome::Created => {
                    tracing::info!("Bootstrapped administrator account '{}'.", username.trim());
                }
                AdminBootstrapOutcome::UsersAlreadyExist => {
                    tracing::info!("Users already exist; ADMIN_USERNAME/ADMIN_PASSWORD ignored.");
                }
            }
        }
        (Ok(_), Err(_)) | (Err(_), Ok(_)) => {
            return Err("ADMIN_USERNAME and ADMIN_PASSWORD must be set together".into());
        }
        (Err(_), Err(_)) => {
            if state.user_repo.count().await? == 0 {
                tracing::warn!(
                    "No user account exists: the catalog is readable anonymously and every write is refused until an administrator is created at /api/auth/register or via ADMIN_USERNAME/ADMIN_PASSWORD."
                );
            }
        }
    }

    let app = app_router(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    tracing::info!("🚀 Ebook server listening on http://{addr} (all interfaces)");
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("Server stopped cleanly.");
    Ok(())
}
