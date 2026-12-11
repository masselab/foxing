pub mod app_password_repo;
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

pub use app_password_repo::SqliteAppPasswordRepository;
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

pub(crate) async fn author_of_book(
    connection: &mut sqlx::SqliteConnection,
    book_id: uuid::Uuid,
) -> Result<Option<String>, DomainError> {
    sqlx::query_scalar("SELECT author_id FROM books WHERE id = ?")
        .bind(book_id.to_string())
        .fetch_optional(&mut *connection)
        .await
        .map_err(repository_error)
}

pub(crate) async fn remove_author_without_books(
    connection: &mut sqlx::SqliteConnection,
    author_id: &str,
) -> Result<(), DomainError> {
    sqlx::query(
        "DELETE FROM authors WHERE id = ? AND NOT EXISTS (SELECT 1 FROM books WHERE books.author_id = authors.id)",
    )
    .bind(author_id)
    .execute(&mut *connection)
    .await
    .map_err(repository_error)?;
    Ok(())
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
