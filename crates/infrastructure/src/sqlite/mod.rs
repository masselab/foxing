pub mod author_repo;
pub mod book_file_repo;
pub mod book_repo;
pub mod device_repo;
pub mod plugin_config_repo;
pub mod session_repo;
pub mod smtp_repo;
pub mod text_limits;
pub mod unit_of_work;
pub mod user_repo;

pub use author_repo::SqliteAuthorRepository;
pub use book_file_repo::SqliteBookFileRepository;
pub use book_repo::SqliteBookRepository;
pub use device_repo::SqliteDeviceRepository;
pub use plugin_config_repo::SqlitePluginConfigRepository;
pub use session_repo::SqliteSessionRepository;
pub use smtp_repo::SqliteSmtpConfigRepository;
pub use text_limits::{stored_text_above_limits, StoredTextAboveLimit};
pub use unit_of_work::SqliteLibraryUnitOfWork;
pub use user_repo::SqliteUserRepository;

use domain::DomainError;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;
use std::str::FromStr;
use std::time::Duration;

pub(crate) fn repository_error(error: sqlx::Error) -> DomainError {
    match &error {
        sqlx::Error::Database(db) if db.message().contains("book_files.content_sha256") => {
            DomainError::Conflict("This exact file is already in the library".to_string())
        }
        sqlx::Error::Database(db) if db.message().contains("book_files.file_path") => {
            DomainError::Conflict("A book file is already registered at this path".to_string())
        }
        sqlx::Error::Database(db) if db.message().contains("devices.email") => {
            DomainError::Conflict("This e-reader address is already registered".to_string())
        }
        _ => DomainError::RepositoryError(error.to_string()),
    }
}

pub async fn begin_write_transaction(
    pool: &SqlitePool,
) -> Result<sqlx::Transaction<'static, sqlx::Sqlite>, sqlx::Error> {
    pool.begin_with("BEGIN IMMEDIATE").await
}

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

pub async fn init_sqlite_pool(database_url: &str) -> Result<SqlitePool, DomainError> {
    let options = SqliteConnectOptions::from_str(database_url)
        .map_err(|e| DomainError::RepositoryError(format!("Invalid SQLite URL: {e}")))?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .map_err(|e| DomainError::RepositoryError(format!("Failed to connect to SQLite: {e}")))?;

    MIGRATOR
        .run(&pool)
        .await
        .map_err(|e| DomainError::RepositoryError(format!("Migration failed: {e}")))?;

    Ok(pool)
}
