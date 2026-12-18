use super::{parse_uuid, repository_error};
use async_trait::async_trait;
use domain::{CatalogIndexRepository, DomainError, IndexEntry, IndexKind, IndexPage, PageRequest};
use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteCatalogIndexRepository {
    pool: SqlitePool,
}

impl SqliteCatalogIndexRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

struct IndexQueries {
    entries: &'static str,
    total: &'static str,
}

fn queries(kind: IndexKind) -> IndexQueries {
    match kind {
        IndexKind::Authors => IndexQueries {
            entries: "SELECT a.id, a.name, \
                      (SELECT COUNT(DISTINCT bc.book_id) FROM book_contributors bc WHERE bc.author_id = a.id) AS book_count \
                      FROM authors a",
            total: "SELECT COUNT(*) FROM authors",
        },
        IndexKind::Series => IndexQueries {
            entries: "SELECT a.id, a.name, \
                      (SELECT COUNT(*) FROM books b WHERE b.series_id = a.id) AS book_count \
                      FROM series a",
            total: "SELECT COUNT(*) FROM series",
        },
    }
}

fn entry_from(row: &SqliteRow) -> Result<IndexEntry, DomainError> {
    let book_count: i64 = row.try_get("book_count").map_err(repository_error)?;
    Ok(IndexEntry {
        id: parse_uuid(row.try_get("id").map_err(repository_error)?)?,
        name: row.try_get("name").map_err(repository_error)?,
        book_count: u64::try_from(book_count)
            .map_err(|e| DomainError::RepositoryError(format!("Invalid book count: {e}")))?,
    })
}

#[async_trait]
impl CatalogIndexRepository for SqliteCatalogIndexRepository {
    async fn page(&self, kind: IndexKind, request: PageRequest) -> Result<IndexPage, DomainError> {
        let queries = queries(kind);
        let total: i64 = sqlx::query_scalar(queries.total)
            .fetch_one(&self.pool)
            .await
            .map_err(repository_error)?;
        let rows = sqlx::query(AssertSqlSafe(format!(
            "{} ORDER BY a.sort_name COLLATE NOCASE, a.id LIMIT ? OFFSET ?",
            queries.entries
        )))
        .bind(i64::from(request.per_page()))
        .bind(
            i64::try_from(request.offset())
                .map_err(|e| DomainError::ValidationError(format!("Page too far: {e}")))?,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(IndexPage {
            entries: rows.iter().map(entry_from).collect::<Result<_, _>>()?,
            total: u64::try_from(total)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid total: {e}")))?,
            page: request.page(),
            per_page: request.per_page(),
        })
    }

    async fn entry(&self, kind: IndexKind, id: Uuid) -> Result<Option<IndexEntry>, DomainError> {
        sqlx::query(AssertSqlSafe(format!(
            "{} WHERE a.id = ?",
            queries(kind).entries
        )))
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(repository_error)?
        .as_ref()
        .map(entry_from)
        .transpose()
    }
}
