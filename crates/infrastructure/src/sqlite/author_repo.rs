use async_trait::async_trait;
use domain::{Author, AuthorRepository, DomainError};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteAuthorRepository {
    pool: SqlitePool,
}

impl SqliteAuthorRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AuthorRepository for SqliteAuthorRepository {
    async fn get_or_create(&self, name: &str) -> Result<Author, DomainError> {
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err(DomainError::ValidationError(
                "Author name cannot be empty".into(),
            ));
        }

        let existing = sqlx::query("SELECT id, name FROM authors WHERE name = ?")
            .bind(trimmed_name)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        if let Some(row) = existing {
            let id_str: String = row.get("id");
            let id = Uuid::parse_str(&id_str).map_err(|e| {
                DomainError::RepositoryError(format!("Invalid UUID in database: {e}"))
            })?;
            let name: String = row.get("name");
            return Ok(Author { id, name });
        }

        let author = Author::new(trimmed_name)?;
        sqlx::query("INSERT INTO authors (id, name) VALUES (?, ?)")
            .bind(author.id.to_string())
            .bind(&author.name)
            .execute(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        Ok(author)
    }

    async fn find_by_name(&self, name: &str) -> Result<Option<Author>, DomainError> {
        let row = sqlx::query("SELECT id, name FROM authors WHERE name = ?")
            .bind(name.trim())
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;
        row.map(|r| {
            let id_str: String = r.get("id");
            let id = Uuid::parse_str(&id_str).map_err(|e| {
                DomainError::RepositoryError(format!("Invalid UUID in database: {e}"))
            })?;
            Ok(Author {
                id,
                name: r.get("name"),
            })
        })
        .transpose()
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<Author>, DomainError> {
        let row = sqlx::query("SELECT id, name FROM authors WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        row.map(|r| {
            let id_str: String = r.get("id");
            let id = Uuid::parse_str(&id_str).map_err(|e| {
                DomainError::RepositoryError(format!("Invalid UUID in database: {e}"))
            })?;
            let name: String = r.get("name");
            Ok(Author { id, name })
        })
        .transpose()
    }

    async fn list_all(&self) -> Result<Vec<Author>, DomainError> {
        let rows = sqlx::query("SELECT id, name FROM authors ORDER BY name ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        let mut authors = Vec::with_capacity(rows.len());
        for r in rows {
            let id_str: String = r.get("id");
            let id = Uuid::parse_str(&id_str).map_err(|e| {
                DomainError::RepositoryError(format!("Invalid UUID in database: {e}"))
            })?;
            let name: String = r.get("name");
            authors.push(Author { id, name });
        }

        Ok(authors)
    }
}
