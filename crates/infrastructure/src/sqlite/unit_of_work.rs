use super::{
    author_of_book, begin_write_transaction, remove_author_without_books, repository_error,
};
use async_trait::async_trait;
use domain::{
    Author, Book, BookFile, BookRegistration, DeletedBook, DomainError, LibraryUnitOfWork,
    RegisteredBook,
};
use sqlx::sqlite::SqliteConnection;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteLibraryUnitOfWork {
    pool: SqlitePool,
}

impl SqliteLibraryUnitOfWork {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

async fn author_in_transaction(
    connection: &mut SqliteConnection,
    name: &str,
) -> Result<Author, DomainError> {
    let candidate = Author::new(name)?;
    let existing = sqlx::query("SELECT id, name FROM authors WHERE name = ?")
        .bind(&candidate.name)
        .fetch_optional(&mut *connection)
        .await
        .map_err(repository_error)?;
    if let Some(row) = existing {
        let id_str: String = row.get("id");
        return Ok(Author {
            id: Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?,
            name: row.get("name"),
        });
    }
    sqlx::query("INSERT INTO authors (id, name) VALUES (?, ?)")
        .bind(candidate.id.to_string())
        .bind(&candidate.name)
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    Ok(candidate)
}

#[async_trait]
impl LibraryUnitOfWork for SqliteLibraryUnitOfWork {
    async fn register_book(
        &self,
        registration: BookRegistration,
    ) -> Result<RegisteredBook, DomainError> {
        if registration.files.is_empty() {
            return Err(DomainError::ValidationError(
                "A book must be registered with at least one file".to_string(),
            ));
        }

        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let author = author_in_transaction(&mut transaction, &registration.author_name).await?;
        let book = Book::new(
            registration.title,
            author.id,
            registration.description,
            registration.cover_path,
        )?;
        sqlx::query(
            "INSERT INTO books (id, title, author_id, description, cover_path, created_at) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(book.id.to_string())
        .bind(&book.title)
        .bind(book.author_id.to_string())
        .bind(&book.description)
        .bind(&book.cover_path)
        .bind(book.created_at.to_rfc3339())
        .execute(&mut *transaction)
        .await
        .map_err(repository_error)?;

        let mut files = Vec::with_capacity(registration.files.len());
        for new_file in registration.files {
            let file = BookFile::new(
                book.id,
                new_file.format,
                new_file.file_path,
                new_file.size_bytes,
            )?;
            let size = i64::try_from(file.size_bytes)
                .map_err(|_| DomainError::ValidationError("Book file is too large".to_string()))?;
            sqlx::query(
                "INSERT INTO book_files (id, book_id, format, file_path, size_bytes, content_sha256) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(file.id.to_string())
            .bind(file.book_id.to_string())
            .bind(file.format.extension())
            .bind(&file.file_path)
            .bind(size)
            .bind(new_file.digest.as_str())
            .execute(&mut *transaction)
            .await
            .map_err(repository_error)?;
            files.push(file);
        }

        transaction.commit().await.map_err(repository_error)?;
        Ok(RegisteredBook {
            author,
            book,
            files,
        })
    }

    async fn revise_book(&self, book: Book, author_name: &str) -> Result<Book, DomainError> {
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let previous_author_id = author_of_book(&mut transaction, book.id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book '{}' not found", book.id)))?;
        let author = author_in_transaction(&mut transaction, author_name).await?;
        let mut revised = book;
        let title = revised.title.clone();
        let description = revised.description.clone();
        revised.update_metadata(title, author.id, description)?;
        let updated =
            sqlx::query("UPDATE books SET title = ?, author_id = ?, description = ? WHERE id = ?")
                .bind(&revised.title)
                .bind(revised.author_id.to_string())
                .bind(&revised.description)
                .bind(revised.id.to_string())
                .execute(&mut *transaction)
                .await
                .map_err(repository_error)?;
        if updated.rows_affected() == 0 {
            return Err(DomainError::NotFound(format!(
                "Book '{}' not found",
                revised.id
            )));
        }
        remove_author_without_books(&mut transaction, &previous_author_id).await?;
        transaction.commit().await.map_err(repository_error)?;
        Ok(revised)
    }

    async fn delete_book(&self, book_id: Uuid) -> Result<DeletedBook, DomainError> {
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let book_id_text = book_id.to_string();
        let book_row = sqlx::query("SELECT author_id, cover_path FROM books WHERE id = ?")
            .bind(&book_id_text)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(repository_error)?
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;
        let author_id: String = book_row.get("author_id");
        let cover_path: Option<String> = book_row.get("cover_path");

        let file_rows = sqlx::query("SELECT id, file_path FROM book_files WHERE book_id = ?")
            .bind(&book_id_text)
            .fetch_all(&mut *transaction)
            .await
            .map_err(repository_error)?;
        let mut file_ids = Vec::with_capacity(file_rows.len());
        let mut file_paths = Vec::with_capacity(file_rows.len());
        for row in file_rows {
            let id_str: String = row.get("id");
            let file_id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid file UUID: {e}")))?;
            file_ids.push(file_id);
            file_paths.push(row.get("file_path"));
        }

        let deleted = sqlx::query("DELETE FROM books WHERE id = ?")
            .bind(&book_id_text)
            .execute(&mut *transaction)
            .await
            .map_err(repository_error)?;
        if deleted.rows_affected() == 0 {
            return Err(DomainError::NotFound(format!("Book '{book_id}' not found")));
        }

        remove_author_without_books(&mut transaction, &author_id).await?;
        transaction.commit().await.map_err(repository_error)?;

        Ok(DeletedBook {
            book_id,
            cover_path,
            file_paths,
            file_ids,
        })
    }
}
