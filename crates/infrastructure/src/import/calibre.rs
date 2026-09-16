use async_trait::async_trait;
use domain::{
    AuthorRepository, Book, BookFile, BookFileRepository, BookFormat, BookRepository,
    CalibreImportReport, CalibreLibraryImporter, DomainError, FileStorage,
};
use sqlx::Row;
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::tempdir;

const MAX_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

fn strip_html_tags(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag_name = String::new();
            while let Some(&c) = chars.peek() {
                if c == '>' {
                    chars.next();
                    break;
                }
                tag_name.push(chars.next().unwrap());
            }
            let lower = tag_name.to_lowercase();
            if lower.starts_with("br") || lower.starts_with("/p") || lower.starts_with("/div") {
                result.push('\n');
            }
        } else {
            result.push(ch);
        }
    }

    result
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn find_calibre_root(dir: &Path) -> Option<PathBuf> {
    if dir.join("metadata.db").exists() {
        return Some(dir.to_path_buf());
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join("metadata.db").exists() {
                return Some(path);
            }
        }
    }
    None
}

fn extract_zip_safely(archive_bytes: &[u8], target_dir: &Path) -> Result<(), DomainError> {
    use std::io::Write;

    let cursor = std::io::Cursor::new(archive_bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| DomainError::ExtractionError(format!("Invalid zip archive: {e}")))?;

    let mut total_extracted: u64 = 0;

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| DomainError::ExtractionError(format!("Failed to read zip entry: {e}")))?;

        let enclosed = match file.enclosed_name() {
            Some(p) => p.to_owned(),
            None => {
                return Err(DomainError::SecurityError(
                    "Malicious relative path detected in archive entry".into(),
                ));
            }
        };

        let dest_path = target_dir.join(&enclosed);

        if file.is_dir() {
            std::fs::create_dir_all(&dest_path)
                .map_err(|e| DomainError::StorageError(e.to_string()))?;
        } else {
            if let Some(parent) = dest_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| DomainError::StorageError(e.to_string()))?;
            }

            let mut out_file = std::fs::File::create(&dest_path)
                .map_err(|e| DomainError::StorageError(e.to_string()))?;

            let mut buffer = [0u8; 8192];
            loop {
                let n = file
                    .read(&mut buffer)
                    .map_err(|e| DomainError::ExtractionError(e.to_string()))?;
                if n == 0 {
                    break;
                }
                total_extracted += n as u64;
                if total_extracted > MAX_ARCHIVE_BYTES {
                    return Err(DomainError::SecurityError(
                        "Archive extraction exceeded maximum limit of 2GB".into(),
                    ));
                }
                out_file
                    .write_all(&buffer[..n])
                    .map_err(|e| DomainError::StorageError(e.to_string()))?;
            }
        }
    }

    Ok(())
}

pub struct SqliteCalibreImporter {
    author_repo: Arc<dyn AuthorRepository>,
    book_repo: Arc<dyn BookRepository>,
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl SqliteCalibreImporter {
    pub fn new(
        author_repo: Arc<dyn AuthorRepository>,
        book_repo: Arc<dyn BookRepository>,
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            author_repo,
            book_repo,
            book_file_repo,
            file_storage,
        }
    }
}

#[async_trait]
impl CalibreLibraryImporter for SqliteCalibreImporter {
    async fn import_from_path(&self, library_path: &Path) -> Result<CalibreImportReport, DomainError> {
        if !library_path.exists() {
            return Err(DomainError::NotFound(format!(
                "Path does not exist: {}",
                library_path.display()
            )));
        }

        let (db_path, library_dir) = if library_path.is_file() {
            let fname = library_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if fname == "metadata.db" || fname.ends_with(".db") {
                let parent = library_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf();
                (library_path.to_path_buf(), parent)
            } else {
                return Err(DomainError::ValidationError(
                    "Expected metadata.db or Calibre library directory".into(),
                ));
            }
        } else {
            let candidate_db = library_path.join("metadata.db");
            if !candidate_db.exists() {
                return Err(DomainError::NotFound(format!(
                    "metadata.db not found in {}",
                    library_path.display()
                )));
            }
            (candidate_db, library_path.to_path_buf())
        };

        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(&db_path)
                    .read_only(true),
            )
            .await
            .map_err(|e| {
                DomainError::RepositoryError(format!("Failed to connect to Calibre database: {e}"))
            })?;

        let mut report = CalibreImportReport::default();
        let mut imported_author_ids = HashSet::new();

        let book_rows = sqlx::query(
            r#"
            SELECT 
                b.id,
                b.title,
                b.path,
                b.has_cover,
                (
                    SELECT GROUP_CONCAT(a.name, ', ')
                    FROM books_authors_link bal
                    JOIN authors a ON bal.author = a.id
                    WHERE bal.book = b.id
                ) as author_names,
                (
                    SELECT c.text
                    FROM comments c
                    WHERE c.book = b.id
                    LIMIT 1
                ) as comment_text
            FROM books b
            ORDER BY b.id ASC
            "#,
        )
        .fetch_all(&pool)
        .await
        .map_err(|e| {
            DomainError::RepositoryError(format!(
                "Failed to query books from Calibre database: {e}"
            ))
        })?;

        for b_row in book_rows {
            let calibre_id: i64 = b_row.get("id");
            let title: String = b_row.get("title");
            let book_path: String = b_row.get("path");
            let author_names: Option<String> = b_row.try_get("author_names").ok().flatten();
            let comment_text: Option<String> = b_row.try_get("comment_text").ok().flatten();

            let trimmed_title = title.trim().to_string();
            if trimmed_title.is_empty() {
                report
                    .errors
                    .push(format!("Book ID {calibre_id}: empty title"));
                report.books_skipped += 1;
                continue;
            }

            let author_name = match author_names {
                Some(ref a) if !a.trim().is_empty() => a.trim().to_string(),
                _ => {
                    report
                        .errors
                        .push(format!("Book ID {calibre_id} ('{trimmed_title}'): missing or empty author"));
                    report.books_skipped += 1;
                    continue;
                }
            };

            let author = match self.author_repo.get_or_create(&author_name).await {
                Ok(a) => a,
                Err(e) => {
                    report.errors.push(format!(
                        "Book ID {calibre_id} ('{trimmed_title}'): author error '{author_name}': {e}"
                    ));
                    report.books_skipped += 1;
                    continue;
                }
            };

            let existing = match self
                .book_repo
                .find_by_title_and_author(&trimmed_title, author.id)
                .await
            {
                Ok(b) => b,
                Err(e) => {
                    report.errors.push(format!(
                        "Book ID {calibre_id} ('{trimmed_title}'): lookup error: {e}"
                    ));
                    report.books_skipped += 1;
                    continue;
                }
            };

            if existing.is_some() {
                report.books_skipped += 1;
                continue;
            }

            let sanitized_author = match self.file_storage.sanitize_path_component(&author.name) {
                Ok(s) => s,
                Err(e) => {
                    report.errors.push(format!(
                        "Book ID {calibre_id} ('{trimmed_title}'): author path sanitization error: {e}"
                    ));
                    report.books_skipped += 1;
                    continue;
                }
            };

            let sanitized_title = match self.file_storage.sanitize_path_component(&trimmed_title) {
                Ok(s) => s,
                Err(e) => {
                    report.errors.push(format!(
                        "Book ID {calibre_id} ('{trimmed_title}'): title path sanitization error: {e}"
                    ));
                    report.books_skipped += 1;
                    continue;
                }
            };

            let calibre_book_dir = library_dir.join(&book_path);
            let mut cover_path = None;
            let possible_covers = ["cover.jpg", "cover.jpeg", "cover.png"];
            for cover_filename in &possible_covers {
                let candidate = calibre_book_dir.join(cover_filename);
                if candidate.exists() && candidate.is_file() {
                    if let Ok(cover_bytes) = tokio::fs::read(&candidate).await {
                        let ext = candidate
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("jpg");
                        let target_cover_rel = format!(
                            "library/{sanitized_author}/{sanitized_title}/cover.{ext}"
                        );
                        if self
                            .file_storage
                            .save_bytes(&target_cover_rel, &cover_bytes)
                            .await
                            .is_ok()
                        {
                            cover_path = Some(target_cover_rel);
                            break;
                        }
                    }
                }
            }

            let description = comment_text
                .map(|c| strip_html_tags(&c))
                .filter(|c| !c.is_empty());

            let book = match Book::new(&trimmed_title, author.id, description, cover_path) {
                Ok(b) => b,
                Err(e) => {
                    report.errors.push(format!(
                        "Book ID {calibre_id} ('{trimmed_title}'): book creation error: {e}"
                    ));
                    report.books_skipped += 1;
                    continue;
                }
            };

            if let Err(e) = self.book_repo.insert(&book).await {
                report.errors.push(format!(
                    "Book ID {calibre_id} ('{trimmed_title}'): book insert error: {e}"
                ));
                report.books_skipped += 1;
                continue;
            }

            let data_rows = sqlx::query(
                "SELECT id, format, name, uncompressed_size FROM data WHERE book = ? ORDER BY id ASC",
            )
            .bind(calibre_id)
            .fetch_all(&pool)
            .await
            .unwrap_or_default();

            for d_row in data_rows {
                let format_str: String = d_row.get("format");
                let data_name: String = d_row.get("name");
                let uncompressed_size: i64 = d_row.try_get("uncompressed_size").unwrap_or(0);

                let book_format = match BookFormat::from_extension(&format_str) {
                    Ok(fmt) => fmt,
                    Err(_) => continue,
                };

                let ext = book_format.extension();
                let candidate_lower = calibre_book_dir.join(format!("{data_name}.{ext}"));
                let candidate_upper =
                    calibre_book_dir.join(format!("{data_name}.{}", format_str.to_uppercase()));

                let candidate_file = if candidate_lower.exists() && candidate_lower.is_file() {
                    Some(candidate_lower)
                } else if candidate_upper.exists() && candidate_upper.is_file() {
                    Some(candidate_upper)
                } else {
                    None
                };

                if let Some(src) = candidate_file {
                    match tokio::fs::read(&src).await {
                        Ok(file_bytes) => {
                            let size_bytes = if file_bytes.is_empty() {
                                uncompressed_size.max(0) as u64
                            } else {
                                file_bytes.len() as u64
                            };
                            if size_bytes == 0 {
                                continue;
                            }
                            let target_file_rel = format!(
                                "library/{sanitized_author}/{sanitized_title}/{sanitized_title}.{ext}"
                            );
                            if let Err(e) = self
                                .file_storage
                                .save_bytes(&target_file_rel, &file_bytes)
                                .await
                            {
                                report.errors.push(format!(
                                    "Book ID {calibre_id} ('{trimmed_title}'): failed to save file: {e}"
                                ));
                                continue;
                            }
                            match BookFile::new(book.id, book_format, target_file_rel, size_bytes) {
                                Ok(bf) => {
                                    if let Err(e) = self.book_file_repo.insert(&bf).await {
                                        report.errors.push(format!(
                                            "Book ID {calibre_id} ('{trimmed_title}'): failed to insert book file: {e}"
                                        ));
                                    } else {
                                        report.files_imported += 1;
                                    }
                                }
                                Err(e) => {
                                    report.errors.push(format!(
                                        "Book ID {calibre_id} ('{trimmed_title}'): invalid book file entity: {e}"
                                    ));
                                }
                            }
                        }
                        Err(e) => {
                            report.errors.push(format!(
                                "Book ID {calibre_id} ('{trimmed_title}'): failed to read file {}: {e}",
                                src.display()
                            ));
                        }
                    }
                }
            }

            report.books_imported += 1;
            imported_author_ids.insert(author.id);
        }

        report.authors_imported = imported_author_ids.len();
        Ok(report)
    }

    async fn import_from_archive(&self, archive_bytes: &[u8]) -> Result<CalibreImportReport, DomainError> {
        let temp = tempdir().map_err(|e| DomainError::StorageError(e.to_string()))?;
        extract_zip_safely(archive_bytes, temp.path())?;

        let calibre_root = find_calibre_root(temp.path()).ok_or_else(|| {
            DomainError::NotFound("Archive does not contain metadata.db".into())
        })?;

        self.import_from_path(&calibre_root).await
    }

    async fn import_from_db_file(&self, db_bytes: &[u8]) -> Result<CalibreImportReport, DomainError> {
        let temp = tempdir().map_err(|e| DomainError::StorageError(e.to_string()))?;
        let db_path = temp.path().join("metadata.db");
        tokio::fs::write(&db_path, db_bytes)
            .await
            .map_err(|e| DomainError::StorageError(e.to_string()))?;

        self.import_from_path(&db_path).await
    }
}
