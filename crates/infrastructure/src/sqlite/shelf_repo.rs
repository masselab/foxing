use super::{parse_uuid, repository_error};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{DomainError, Shelf, ShelfOwner, ShelfRepository, ShelfSummary};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

const SHELF_COLUMNS: &str = "s.id, s.name, s.owner_id, s.created_at, s.updated_at";
const VISIBLE_TO_VIEWER: &str = "(s.owner_id IS NULL OR s.owner_id = ?)";

#[derive(Clone)]
pub struct SqliteShelfRepository {
    pool: SqlitePool,
}

impl SqliteShelfRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn timestamp(row: &SqliteRow, column: &str) -> Result<DateTime<Utc>, DomainError> {
    let raw: String = row.get(column);
    DateTime::parse_from_rfc3339(&raw)
        .map(|parsed| parsed.with_timezone(&Utc))
        .map_err(|e| DomainError::RepositoryError(format!("Invalid shelf {column}: {e}")))
}

fn shelf_from(row: &SqliteRow) -> Result<Shelf, DomainError> {
    let owner_id: Option<String> = row.get("owner_id");
    Ok(Shelf {
        id: parse_uuid(row.get("id"))?,
        name: row.get("name"),
        owner: match owner_id {
            Some(owner_id) => ShelfOwner::Private(parse_uuid(&owner_id)?),
            None => ShelfOwner::Shared,
        },
        created_at: timestamp(row, "created_at")?,
        updated_at: timestamp(row, "updated_at")?,
    })
}

fn name_key(name: &str) -> String {
    name.to_lowercase()
}

fn owner_column(owner: ShelfOwner) -> Option<String> {
    match owner {
        ShelfOwner::Shared => None,
        ShelfOwner::Private(owner_id) => Some(owner_id.to_string()),
    }
}

#[async_trait]
impl ShelfRepository for SqliteShelfRepository {
    async fn insert(&self, shelf: &Shelf) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO shelves (id, name, name_key, owner_id, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(shelf.id.to_string())
        .bind(&shelf.name)
        .bind(name_key(&shelf.name))
        .bind(owner_column(shelf.owner))
        .bind(shelf.created_at.to_rfc3339())
        .bind(shelf.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }

    async fn get(&self, id: Uuid) -> Result<Option<Shelf>, DomainError> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {SHELF_COLUMNS} FROM shelves s WHERE s.id = ?"
        )))
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?
        .as_ref()
        .map(shelf_from)
        .transpose()
    }

    async fn list_visible_to(&self, user_id: Uuid) -> Result<Vec<ShelfSummary>, DomainError> {
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {SHELF_COLUMNS}, \
             (SELECT COUNT(*) FROM shelf_books sb WHERE sb.shelf_id = s.id) AS book_count \
             FROM shelves s WHERE {VISIBLE_TO_VIEWER} \
             ORDER BY s.owner_id IS NOT NULL, s.name_key, s.id"
        )))
        .bind(user_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(repository_error)?;
        rows.iter()
            .map(|row| {
                let book_count: i64 = row.get("book_count");
                Ok(ShelfSummary {
                    shelf: shelf_from(row)?,
                    book_count: u64::try_from(book_count).map_err(|e| {
                        DomainError::RepositoryError(format!("Invalid shelf book count: {e}"))
                    })?,
                })
            })
            .collect()
    }

    async fn shelves_holding(
        &self,
        book_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<Uuid>, DomainError> {
        let ids: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT s.id FROM shelves s JOIN shelf_books sb ON sb.shelf_id = s.id \
             WHERE sb.book_id = ? AND {VISIBLE_TO_VIEWER} ORDER BY s.id"
        )))
        .bind(book_id.to_string())
        .bind(user_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(repository_error)?;
        ids.iter().map(|id| parse_uuid(id)).collect()
    }

    async fn rename(&self, shelf: &Shelf) -> Result<(), DomainError> {
        let renamed =
            sqlx::query("UPDATE shelves SET name = ?, name_key = ?, updated_at = ? WHERE id = ?")
                .bind(&shelf.name)
                .bind(name_key(&shelf.name))
                .bind(shelf.updated_at.to_rfc3339())
                .bind(shelf.id.to_string())
                .execute(&self.pool)
                .await
                .map_err(repository_error)?;
        if renamed.rows_affected() == 1 {
            Ok(())
        } else {
            Err(DomainError::NotFound(format!(
                "Shelf '{}' not found",
                shelf.id
            )))
        }
    }

    async fn delete(&self, id: Uuid) -> Result<bool, DomainError> {
        let deleted = sqlx::query("DELETE FROM shelves WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(deleted.rows_affected() == 1)
    }

    async fn add_book(
        &self,
        shelf_id: Uuid,
        book_id: Uuid,
        added_at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO shelf_books (shelf_id, book_id, position, added_at) \
             SELECT ?1, ?2, COALESCE(MAX(position) + 1, 0), ?3 FROM shelf_books WHERE shelf_id = ?1 \
             ON CONFLICT (shelf_id, book_id) DO NOTHING",
        )
        .bind(shelf_id.to_string())
        .bind(book_id.to_string())
        .bind(added_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }

    async fn remove_book(&self, shelf_id: Uuid, book_id: Uuid) -> Result<bool, DomainError> {
        let removed = sqlx::query("DELETE FROM shelf_books WHERE shelf_id = ? AND book_id = ?")
            .bind(shelf_id.to_string())
            .bind(book_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(removed.rows_affected() == 1)
    }
}
