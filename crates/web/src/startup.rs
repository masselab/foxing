use crate::bootstrap::{AppConfig, DeliveryBackend};
use crate::client_address::{
    ClientSignInLimit, NetworkGateways, TrustedProxies, CLIENT_SIGNIN_LIMIT_SETTING, TRUSTED_PROXIES_SETTING,
};
use crate::reader_limits::ReaderQuotas;
use crate::security::SecurityConfig;
use crate::state::AppState;
use application::{AdminBootstrapOutcome, BackfillContentDigestsUseCase, PluginRegistry};
use domain::DomainError;
use infrastructure::crypto::{AppSecret, SecretCipher};
use infrastructure::plugins::discover_external_plugins;
use infrastructure::sqlite::{stored_text_above_limits, SqliteSmtpConfigRepository};
use sqlx::SqlitePool;
use std::env;
use std::path::PathBuf;

pub struct RuntimeSettings {
    pub database_url: String,
    pub port: u16,
    pub app: AppConfig,
    pub admin_credentials: Option<(String, String)>,
}

fn env_flag(name: &str) -> Result<bool, DomainError> {
    match env::var(name) {
        Err(_) => Ok(false),
        Ok(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" | "" => Ok(false),
            other => Err(DomainError::ValidationError(format!(
                "{name} must be a boolean, got '{other}'"
            ))),
        },
    }
}

fn env_or(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_string())
}

fn load_app_secret(library_dir: &str) -> Result<AppSecret, DomainError> {
    if let Ok(passphrase) = env::var("APP_SECRET") {
        return AppSecret::from_passphrase(&passphrase);
    }
    let secret_path = PathBuf::from(library_dir).join(".app_secret");
    tracing::warn!(
        "APP_SECRET is not set; using the persisted secret at '{}'",
        secret_path.display()
    );
    AppSecret::load_or_create(&secret_path)
}

fn admin_credentials() -> Result<Option<(String, String)>, DomainError> {
    match (env::var("ADMIN_USERNAME"), env::var("ADMIN_PASSWORD")) {
        (Ok(username), Ok(password)) => Ok(Some((username, password))),
        (Err(_), Err(_)) => Ok(None),
        _ => Err(DomainError::ValidationError(
            "ADMIN_USERNAME and ADMIN_PASSWORD must be set together".to_string(),
        )),
    }
}

pub fn settings_from_env() -> Result<RuntimeSettings, DomainError> {
    let library_dir = env_or("LIBRARY_PATH", "./library");
    let port = match env::var("PORT") {
        Ok(raw) => raw.trim().parse().map_err(|e| {
            DomainError::ValidationError(format!("PORT must be a port number: {e}"))
        })?,
        Err(_) => 3000,
    };
    let security = SecurityConfig {
        allow_plugin_upload: env_flag("ALLOW_PLUGIN_UPLOAD")?,
        import_root: env::var("IMPORT_ROOT")
            .ok()
            .filter(|root| !root.trim().is_empty())
            .map(PathBuf::from),
        secure_cookies: env_flag("COOKIE_SECURE")?,
        trusted_proxies: TrustedProxies::parse(&env::var(TRUSTED_PROXIES_SETTING).unwrap_or_default())?,
        network_gateways: NetworkGateways::read_from_host()?,
        client_signin_limit: ClientSignInLimit::parse(env::var(CLIENT_SIGNIN_LIMIT_SETTING).ok().as_deref())?,
        ..SecurityConfig::default()
    };
    announce_client_identification(&security);
    Ok(RuntimeSettings {
        database_url: env_or("DATABASE_URL", "sqlite://library.db?mode=rwc"),
        port,
        admin_credentials: admin_credentials()?,
        app: AppConfig {
            app_secret: load_app_secret(&library_dir)?,
            library_dir: PathBuf::from(library_dir),
            plugins_dir: PathBuf::from(env_or("PLUGINS_PATH", "./plugins")),
            islands_dir: PathBuf::from(env_or("ISLANDS_PATH", "./islands-pkg")),
            delivery: DeliveryBackend::Smtp,
            security,
            reader_quotas: ReaderQuotas::DEFAULT,
        },
    })
}

fn announce_client_identification(security: &SecurityConfig) {
    if security.client_signin_limit == ClientSignInLimit::Off {
        tracing::warn!("{CLIENT_SIGNIN_LIMIT_SETTING}=off: failed sign-ins are limited per username only, not per client");
    }
    if !security.network_gateways.addresses().is_empty() {
        tracing::info!(
            "Network gateways {:?}: sign-ins resolved to these addresses are limited per username only",
            security.network_gateways.addresses()
        );
    }
}

pub fn islands_bundle_present(config: &AppConfig) -> bool {
    config.islands_dir.join("boot.js").is_file() && config.islands_dir.join("islands_bg.wasm").is_file()
}

pub fn discover_plugins(config: &AppConfig) -> Result<PluginRegistry, DomainError> {
    let registry = PluginRegistry::new();
    for plugin in discover_external_plugins(&config.plugins_dir)? {
        tracing::info!(
            "Loaded external plugin: {} ({})",
            plugin.id(),
            plugin.metadata().name
        );
        registry.register_preprocessor(plugin)?;
    }
    Ok(registry)
}

pub async fn encrypt_legacy_secrets(
    pool: &SqlitePool,
    config: &AppConfig,
) -> Result<(), DomainError> {
    let migrated = SqliteSmtpConfigRepository::new(
        pool.clone(),
        SecretCipher::new(&config.app_secret, "smtp-password"),
    )
    .encrypt_legacy_plaintext_passwords()
    .await?;
    if migrated > 0 {
        tracing::info!("Encrypted {migrated} legacy plaintext SMTP password(s) at rest.");
    }
    Ok(())
}

pub async fn warn_about_stored_text_above_limits(pool: &SqlitePool) {
    match stored_text_above_limits(pool).await {
        Ok(above_limits) => {
            for above_limit in above_limits {
                tracing::warn!(
                    "{} stored {}(s) are longer than {} characters; they stay unchanged until edited ({} ids: {})",
                    above_limit.ids.len(),
                    above_limit.field,
                    above_limit.max_chars,
                    above_limit.table,
                    above_limit.ids.join(", ")
                );
            }
        }
        Err(error) => tracing::error!("Cannot check stored text against the length limits: {error}"),
    }
}

pub async fn backfill_content_digests(state: &AppState) {
    let use_case =
        BackfillContentDigestsUseCase::new(state.file_repo.clone(), state.file_storage.clone());
    match use_case.execute().await {
        Ok(report) if report.recorded + report.duplicates + report.unreadable == 0 => {}
        Ok(report) => tracing::info!(
            "Recorded content digests for {} legacy book file(s); {} duplicate(s) and {} unreadable file(s) left without one.",
            report.recorded,
            report.duplicates,
            report.unreadable
        ),
        Err(error) => tracing::error!("Content digest backfill stopped: {error}"),
    }
}

pub async fn bootstrap_admin(
    state: &AppState,
    credentials: Option<(String, String)>,
) -> Result<(), DomainError> {
    match credentials {
        Some((username, password)) => {
            match state
                .bootstrap_admin_use_case
                .execute(&username, &password)
                .await?
            {
                AdminBootstrapOutcome::Created(admin) => {
                    tracing::info!("Bootstrapped administrator account '{}'.", admin.username);
                }
                AdminBootstrapOutcome::UsersAlreadyExist => {
                    tracing::info!("Users already exist; ADMIN_USERNAME/ADMIN_PASSWORD ignored.");
                }
            }
        }
        None if !state.account_directory_use_case.has_accounts().await? => {
            tracing::warn!(
                "No user account exists: the catalog is readable anonymously and every write is refused until an administrator is created at /api/auth/register or via ADMIN_USERNAME/ADMIN_PASSWORD."
            );
        }
        None => {}
    }
    Ok(())
}
