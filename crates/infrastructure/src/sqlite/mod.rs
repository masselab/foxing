pub mod app_password_repo;
pub mod author_repo;
pub mod book_file_repo;
pub mod book_repo;
pub mod catalog_index_repo;
mod catalog_links;
pub mod device_repo;
pub mod hardcover_repo;
pub mod koreader_progress_repo;
pub mod plugin_config_repo;
pub mod reading_repo;
pub mod reading_status_repo;
pub mod session_repo;
pub mod shelf_repo;
pub mod smtp_repo;
pub mod text_limits;
pub mod unit_of_work;
pub mod user_repo;

pub use app_password_repo::SqliteAppPasswordRepository;
pub use author_repo::SqliteAuthorRepository;
pub use book_file_repo::SqliteBookFileRepository;
pub use book_repo::SqliteBookRepository;
pub use catalog_index_repo::SqliteCatalogIndexRepository;
pub use device_repo::SqliteDeviceRepository;
pub use hardcover_repo::SqliteHardcoverAccountRepository;
pub use koreader_progress_repo::SqliteKoreaderProgressRepository;
pub use plugin_config_repo::SqlitePluginConfigRepository;
pub use reading_repo::SqliteReadingRepository;
pub use reading_status_repo::SqliteReadingStatusRepository;
pub use session_repo::SqliteSessionRepository;
pub use shelf_repo::SqliteShelfRepository;
pub use smtp_repo::SqliteSmtpConfigRepository;
pub use text_limits::{stored_text_above_limits, StoredTextAboveLimit};
pub use unit_of_work::SqliteLibraryUnitOfWork;
pub use user_repo::SqliteUserRepository;

use domain::{
    author_sort_name, Author, Contributor, ContributorList, ContributorRole, DomainError,
};
use sqlx::sqlite::SqliteConnection;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;
use sqlx::{AssertSqlSafe, Row};
use std::str::FromStr;
use std::time::Duration;
use uuid::Uuid;

pub(crate) fn repository_error(error: sqlx::Error) -> DomainError {
    match &error {
        sqlx::Error::Database(db) if db.message().contains("book_files.content_sha256") => {
            DomainError::Conflict("This exact file is already in the library".to_string())
        }
        sqlx::Error::Database(db) if db.message().contains("book_files.file_path") => {
            DomainError::Conflict("A book file is already registered at this path".to_string())
        }
        sqlx::Error::Database(db)
            if db.is_unique_violation() && db.message().contains("shelves.") =>
        {
            DomainError::Conflict("A shelf with this name already exists".to_string())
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

pub(crate) fn contributors_from_json(raw: &str) -> Result<Vec<Contributor>, DomainError> {
    let rows: Vec<(String, String, String, String)> = serde_json::from_str(raw)
        .map_err(|e| DomainError::RepositoryError(format!("Invalid contributor list: {e}")))?;
    rows.into_iter()
        .map(|(id, name, sort_name, role)| {
            Ok(Contributor {
                author: Author {
                    id: parse_uuid(&id)?,
                    name,
                    sort_name,
                },
                role: ContributorRole::from_code(&role)?,
            })
        })
        .collect()
}

pub(crate) fn timestamp(
    row: &sqlx::sqlite::SqliteRow,
    column: &str,
) -> Result<chrono::DateTime<chrono::Utc>, DomainError> {
    let raw: String = row.try_get(column).map_err(repository_error)?;
    chrono::DateTime::parse_from_rfc3339(&raw)
        .map(|parsed| parsed.with_timezone(&chrono::Utc))
        .map_err(|e| DomainError::RepositoryError(format!("Invalid {column}: {e}")))
}

pub(crate) fn parse_uuid(raw: &str) -> Result<Uuid, DomainError> {
    Uuid::parse_str(raw).map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))
}

pub(crate) struct NamedTable {
    pub(crate) select: &'static str,
    pub(crate) insert: &'static str,
    pub(crate) sorted: bool,
}

pub(crate) struct NamedRow {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    pub(crate) sort_name: String,
}

impl NamedRow {
    pub(crate) fn new(name: &str, sort_name: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.to_string(),
            sort_name: sort_name.to_string(),
        }
    }
}

const AUTHORS: NamedTable = NamedTable {
    select: "SELECT id, name, COALESCE(sort_name, name) AS sort_name FROM authors WHERE name = ?",
    insert: "INSERT INTO authors (id, name, sort_name) VALUES (?, ?, ?)",
    sorted: true,
};

pub(crate) async fn find_or_insert_named(
    connection: &mut SqliteConnection,
    table: &NamedTable,
    candidate: NamedRow,
) -> Result<NamedRow, DomainError> {
    let existing = sqlx::query(table.select)
        .bind(&candidate.name)
        .fetch_optional(&mut *connection)
        .await
        .map_err(repository_error)?;
    if let Some(row) = existing {
        return Ok(NamedRow {
            id: parse_uuid(&row.try_get::<String, _>("id").map_err(repository_error)?)?,
            name: row.try_get("name").map_err(repository_error)?,
            sort_name: row.try_get("sort_name").map_err(repository_error)?,
        });
    }
    let insert = sqlx::query(table.insert)
        .bind(candidate.id.to_string())
        .bind(&candidate.name);
    let insert = if table.sorted {
        insert.bind(&candidate.sort_name)
    } else {
        insert
    };
    insert
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    Ok(candidate)
}

pub(crate) async fn author_in_transaction(
    connection: &mut SqliteConnection,
    name: &str,
    sort_name: Option<&str>,
) -> Result<Author, DomainError> {
    let candidate = Author::with_sort_name(name, sort_name)?;
    let row = find_or_insert_named(
        connection,
        &AUTHORS,
        NamedRow {
            id: candidate.id,
            name: candidate.name,
            sort_name: candidate.sort_name,
        },
    )
    .await?;
    Ok(Author {
        id: row.id,
        name: row.name,
        sort_name: row.sort_name,
    })
}

pub(crate) async fn write_contributors(
    connection: &mut SqliteConnection,
    book_id: Uuid,
    contributors: &[Contributor],
) -> Result<(), DomainError> {
    sqlx::query("DELETE FROM book_contributors WHERE book_id = ?")
        .bind(book_id.to_string())
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    for (position, contributor) in contributors.iter().enumerate() {
        sqlx::query(
            "INSERT INTO book_contributors (book_id, author_id, role, position) VALUES (?, ?, ?, ?)",
        )
        .bind(book_id.to_string())
        .bind(contributor.author.id.to_string())
        .bind(contributor.role.code())
        .bind(i64::try_from(position).map_err(|_| {
            DomainError::ValidationError("Too many contributors".to_string())
        })?)
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    }
    refresh_author_sort(connection, book_id).await
}

pub(crate) async fn resolve_contributors(
    connection: &mut SqliteConnection,
    contributors: &ContributorList,
) -> Result<Vec<Contributor>, DomainError> {
    let mut resolved = Vec::with_capacity(contributors.items().len());
    for contributor in contributors.items() {
        let author = author_in_transaction(
            connection,
            &contributor.name,
            contributor.sort_name.as_deref(),
        )
        .await?;
        let duplicate = resolved
            .iter()
            .any(|kept: &Contributor| kept.author.id == author.id && kept.role == contributor.role);
        if !duplicate {
            resolved.push(Contributor {
                author,
                role: contributor.role,
            });
        }
    }
    Ok(resolved)
}

const CREDITED_SORT_KEY: &str =
    "SELECT group_concat(COALESCE(a.sort_name, a.name), ' & ' ORDER BY bc.position) \
     FROM book_contributors bc JOIN authors a ON a.id = bc.author_id WHERE bc.book_id = books.id";

fn author_sort_update() -> String {
    format!(
        "UPDATE books SET author_sort = COALESCE(({CREDITED_SORT_KEY} AND bc.role = 'aut'), ({CREDITED_SORT_KEY}), '')"
    )
}

async fn refresh_author_sort(
    connection: &mut SqliteConnection,
    book_id: Uuid,
) -> Result<(), DomainError> {
    sqlx::query(AssertSqlSafe(format!(
        "{} WHERE id = ?",
        author_sort_update()
    )))
    .bind(book_id.to_string())
    .execute(&mut *connection)
    .await
    .map_err(repository_error)?;
    Ok(())
}

async fn fill_missing_author_sort_names(pool: &SqlitePool) -> Result<(), DomainError> {
    let mut transaction = begin_write_transaction(pool)
        .await
        .map_err(repository_error)?;
    let unsorted: Vec<(String, String)> =
        sqlx::query_as("SELECT id, name FROM authors WHERE sort_name IS NULL")
            .fetch_all(&mut *transaction)
            .await
            .map_err(repository_error)?;
    if unsorted.is_empty() {
        return Ok(());
    }
    for (id, name) in &unsorted {
        sqlx::query("UPDATE authors SET sort_name = ? WHERE id = ?")
            .bind(author_sort_name(name))
            .bind(id)
            .execute(&mut *transaction)
            .await
            .map_err(repository_error)?;
    }
    sqlx::query(AssertSqlSafe(author_sort_update()))
        .execute(&mut *transaction)
        .await
        .map_err(repository_error)?;
    transaction.commit().await.map_err(repository_error)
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
    fill_missing_author_sort_names(&pool).await?;

    Ok(pool)
}
