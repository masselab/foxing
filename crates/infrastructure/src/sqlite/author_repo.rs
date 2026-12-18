use super::{author_in_transaction, begin_write_transaction, parse_uuid, repository_error};
use async_trait::async_trait;
use domain::{Author, AuthorRepository, DomainError};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

const AUTHOR_COLUMNS: &str = "SELECT id, name, COALESCE(sort_name, name) AS sort_name FROM authors";

#[derive(Clone)]
pub struct SqliteAuthorRepository {
    pool: SqlitePool,
}

impl SqliteAuthorRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn author_from_row(row: SqliteRow) -> Result<Author, DomainError> {
    Ok(Author {
        id: parse_uuid(&row.try_get::<String, _>("id").map_err(repository_error)?)?,
        name: row.try_get("name").map_err(repository_error)?,
        sort_name: row.try_get("sort_name").map_err(repository_error)?,
    })
}

#[async_trait]
impl AuthorRepository for SqliteAuthorRepository {
    async fn get_or_create(&self, name: &str) -> Result<Author, DomainError> {
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let author = author_in_transaction(&mut transaction, name, None).await?;
        transaction.commit().await.map_err(repository_error)?;
        Ok(author)
    }

    async fn find_by_name(&self, name: &str) -> Result<Option<Author>, DomainError> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{AUTHOR_COLUMNS} WHERE name = ?"
        )))
        .bind(name.trim())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?
        .map(author_from_row)
        .transpose()
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<Author>, DomainError> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{AUTHOR_COLUMNS} WHERE id = ?"
        )))
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?
        .map(author_from_row)
        .transpose()
    }

    async fn list_all(&self) -> Result<Vec<Author>, DomainError> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "{AUTHOR_COLUMNS} ORDER BY sort_name COLLATE NOCASE, id"
        )))
        .fetch_all(&self.pool)
        .await
        .map_err(repository_error)?
        .into_iter()
        .map(author_from_row)
        .collect()
    }
}
