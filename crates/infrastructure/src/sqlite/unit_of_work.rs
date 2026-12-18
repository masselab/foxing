use super::catalog_links::{
    book_links, insert_book, remove_unlinked, resolve_classification, write_book_details,
};
use super::{begin_write_transaction, repository_error, resolve_contributors};
use async_trait::async_trait;
use domain::{
    Book, BookFile, BookRegistration, Classification, ContributorList, DeletedBook, DomainError,
    LibraryUnitOfWork, RegisteredBook,
};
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
        let contributors =
            resolve_contributors(&mut transaction, &registration.contributors).await?;
        let mut book = Book::new(
            registration.title,
            contributors,
            registration.description,
            registration.cover_path,
        )?;
        (book.series, book.tags) =
            resolve_classification(&mut transaction, &registration.classification).await?;
        book.sort_title_as(registration.title_sort.as_deref())?;
        book.publication = registration.publication;
        if let Some(added_at) = registration.added_at {
            book.created_at = added_at;
        }
        book.publication.publisher = insert_book(&mut transaction, &book).await?;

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
        Ok(RegisteredBook { book, files })
    }

    async fn revise_book(
        &self,
        book: Book,
        contributors: ContributorList,
        classification: Classification,
    ) -> Result<Book, DomainError> {
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let previous_links = book_links(&mut transaction, book.id).await?;
        let mut revised = book;
        let resolved = resolve_contributors(&mut transaction, &contributors).await?;
        revised.replace_contributors(resolved)?;
        (revised.series, revised.tags) =
            resolve_classification(&mut transaction, &classification).await?;
        let exists: Option<i64> = sqlx::query_scalar("SELECT 1 FROM books WHERE id = ?")
            .bind(revised.id.to_string())
            .fetch_optional(&mut *transaction)
            .await
            .map_err(repository_error)?;
        if exists.is_none() {
            return Err(DomainError::NotFound(format!(
                "Book '{}' not found",
                revised.id
            )));
        }
        revised.publication.publisher = write_book_details(&mut transaction, &revised).await?;
        remove_unlinked(&mut transaction, &previous_links).await?;
        transaction.commit().await.map_err(repository_error)?;
        Ok(revised)
    }

    async fn delete_book(&self, book_id: Uuid) -> Result<DeletedBook, DomainError> {
        let mut transaction = begin_write_transaction(&self.pool)
            .await
            .map_err(repository_error)?;
        let book_id_text = book_id.to_string();
        let links = book_links(&mut transaction, book_id).await?;
        let book_row = sqlx::query("SELECT cover_path FROM books WHERE id = ?")
            .bind(&book_id_text)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(repository_error)?
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;
        let cover_path: Option<String> =
            book_row.try_get("cover_path").map_err(repository_error)?;

        let file_rows = sqlx::query("SELECT id, file_path FROM book_files WHERE book_id = ?")
            .bind(&book_id_text)
            .fetch_all(&mut *transaction)
            .await
            .map_err(repository_error)?;
        let mut file_ids = Vec::with_capacity(file_rows.len());
        let mut file_paths = Vec::with_capacity(file_rows.len());
        for row in file_rows {
            let id_str: String = row.try_get("id").map_err(repository_error)?;
            let file_id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid file UUID: {e}")))?;
            file_ids.push(file_id);
            file_paths.push(row.try_get("file_path").map_err(repository_error)?);
        }

        let deleted = sqlx::query("DELETE FROM books WHERE id = ?")
            .bind(&book_id_text)
            .execute(&mut *transaction)
            .await
            .map_err(repository_error)?;
        if deleted.rows_affected() == 0 {
            return Err(DomainError::NotFound(format!("Book '{book_id}' not found")));
        }

        remove_unlinked(&mut transaction, &links).await?;
        transaction.commit().await.map_err(repository_error)?;

        Ok(DeletedBook {
            book_id,
            cover_path,
            file_paths,
            file_ids,
        })
    }
}
