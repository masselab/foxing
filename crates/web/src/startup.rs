use crate::bootstrap::{AppConfig, DeliveryBackend};
use crate::delivery_limits::DeliveryLimits;
use crate::reader_limits::ReaderQuotas;
use crate::security::SecurityConfig;
use crate::state::AppState;
use crate::trusted_proxy::{TrustedProxyConfig, TrustedProxySettings};
use application::{AdminBootstrapOutcome, BackfillContentDigestsUseCase, PluginRegistry};
use domain::DomainError;
use infrastructure::crypto::{AppSecret, SecretCipher};
use infrastructure::hardcover::{HardcoverConfig, DEFAULT_HARDCOVER_API_URL};
use infrastructure::online_metadata::{
    service_url, ApiKey, OnlineLookupLimits, OnlineMetadataConfig, OnlineMetadataServices, Url,
};
use infrastructure::plugins::discover_external_plugins;
use infrastructure::sqlite::{stored_text_above_limits, SqliteSmtpConfigRepository};
use sqlx::SqlitePool;
use std::env;
use std::num::NonZeroU32;
use std::path::PathBuf;

pub struct RuntimeSettings {
    pub database_url: String,
    pub port: u16,
    pub app: AppConfig,
    pub admin_credentials: AdminCredentials,
    pub auto_import_dir: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct AdminCredentials {
    pub username: Option<String>,
    pub password: Option<String>,
}

impl AdminCredentials {
    fn is_empty(&self) -> bool {
        self.username.is_none() && self.password.is_none()
    }
}

const FIRST_ADMIN_RULES: &str = "no account exists yet: set both ADMIN_USERNAME (3 to 50 characters: letters, digits, '_' or '-') and ADMIN_PASSWORD (6 to 128 characters) to create the first administrator";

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

fn env_positive(name: &str, default: NonZeroU32) -> Result<NonZeroU32, DomainError> {
    match non_blank_env(name) {
        None => Ok(default),
        Some(raw) => raw.trim().parse().map_err(|_| {
            DomainError::ValidationError(format!(
                "{name} must be a whole number above 0, got '{raw}'"
            ))
        }),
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

fn non_blank_env(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn admin_credentials() -> AdminCredentials {
    AdminCredentials {
        username: non_blank_env("ADMIN_USERNAME"),
        password: non_blank_env("ADMIN_PASSWORD"),
    }
}

fn auto_import_dir() -> Result<Option<PathBuf>, DomainError> {
    let Some(raw) = non_blank_env("AUTO_IMPORT_PATH") else {
        return Ok(None);
    };
    let dir = PathBuf::from(raw);
    if dir.is_dir() {
        Ok(Some(dir))
    } else {
        Err(DomainError::ValidationError(format!(
            "AUTO_IMPORT_PATH must be an existing directory, got '{}'",
            dir.display()
        )))
    }
}

fn online_metadata_from_env() -> Result<OnlineMetadataConfig, DomainError> {
    let defaults = OnlineMetadataServices::default();
    let url = |name: &str, default: &Url| match non_blank_env(name) {
        Some(raw) => service_url(name, &raw),
        None => Ok(default.clone()),
    };
    OnlineMetadataConfig::new(
        OnlineMetadataServices {
            open_library: url("OPEN_LIBRARY_URL", &defaults.open_library)?,
            open_library_covers: url("OPEN_LIBRARY_COVERS_URL", &defaults.open_library_covers)?,
            google_books: url("GOOGLE_BOOKS_URL", &defaults.google_books)?,
            google_books_covers: url("GOOGLE_BOOKS_COVERS_URL", &defaults.google_books_covers)?,
            google_books_api_key: non_blank_env("GOOGLE_BOOKS_API_KEY")
                .as_deref()
                .and_then(ApiKey::new),
        },
        OnlineLookupLimits::default(),
    )
}

fn hardcover_config() -> Option<HardcoverConfig> {
    non_blank_env("HARDCOVER_CLIENT_ID").map(|client_id| HardcoverConfig {
        client_id,
        api_url: env_or("HARDCOVER_API_URL", DEFAULT_HARDCOVER_API_URL),
    })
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
        trusted_proxy: TrustedProxyConfig::from_settings(TrustedProxySettings {
            enabled: env_flag("TRUSTED_PROXY_AUTH")?,
            cidrs: non_blank_env("TRUSTED_PROXY_CIDRS"),
            user_header: non_blank_env("TRUSTED_PROXY_USER_HEADER"),
            groups_header: non_blank_env("TRUSTED_PROXY_GROUPS_HEADER"),
            admin_users: non_blank_env("TRUSTED_PROXY_ADMIN_USERS"),
            admin_group: non_blank_env("TRUSTED_PROXY_ADMIN_GROUP"),
        })?,
        delivery: DeliveryLimits {
            sends_per_hour: env_positive(
                "DELIVERY_SENDS_PER_HOUR",
                DeliveryLimits::DEFAULT_SENDS_PER_HOUR,
            )?,
            ..DeliveryLimits::default()
        },
        ..SecurityConfig::default()
    };
    Ok(RuntimeSettings {
        database_url: env_or("DATABASE_URL", "sqlite://library.db?mode=rwc"),
        port,
        admin_credentials: admin_credentials(),
        auto_import_dir: auto_import_dir()?,
        app: AppConfig {
            app_secret: load_app_secret(&library_dir)?,
            library_dir: PathBuf::from(library_dir),
            plugins_dir: PathBuf::from(env_or("PLUGINS_PATH", "./plugins")),
            islands_dir: PathBuf::from(env_or("ISLANDS_PATH", "./islands-pkg")),
            delivery: DeliveryBackend::Smtp,
            security,
            reader_quotas: ReaderQuotas::DEFAULT,
            online_metadata: online_metadata_from_env()?,
            hardcover: hardcover_config(),
        },
    })
}

pub fn islands_bundle_present(config: &AppConfig) -> bool {
    config.islands_dir.join("boot.js").is_file()
        && config.islands_dir.join("islands_bg.wasm").is_file()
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
        Err(error) => {
            tracing::error!("Cannot check stored text against the length limits: {error}")
        }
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

fn first_admin_refusal(detail: &str) -> DomainError {
    DomainError::ValidationError(format!("{FIRST_ADMIN_RULES} ({detail})"))
}

pub async fn bootstrap_admin(
    state: &AppState,
    credentials: AdminCredentials,
) -> Result<(), DomainError> {
    if state.account_directory_use_case.has_accounts().await? {
        if !credentials.is_empty() {
            tracing::info!("Accounts already exist; ADMIN_USERNAME/ADMIN_PASSWORD ignored.");
        }
        return Ok(());
    }
    let (username, password) = match (credentials.username, credentials.password) {
        (Some(username), Some(password)) => (username, password),
        (Some(_), None) => return Err(first_admin_refusal("ADMIN_PASSWORD is empty")),
        (None, Some(_)) => return Err(first_admin_refusal("ADMIN_USERNAME is empty")),
        (None, None) => return Err(first_admin_refusal("both are empty")),
    };
    match state
        .bootstrap_admin_use_case
        .execute(&username, &password)
        .await
    {
        Ok(AdminBootstrapOutcome::Created(admin)) => {
            tracing::info!("Bootstrapped administrator account '{}'.", admin.username);
            Ok(())
        }
        Ok(AdminBootstrapOutcome::UsersAlreadyExist) => {
            tracing::info!("Accounts already exist; ADMIN_USERNAME/ADMIN_PASSWORD ignored.");
            Ok(())
        }
        Err(DomainError::ValidationError(reason)) => Err(first_admin_refusal(&reason)),
        Err(other) => Err(other),
    }
}
