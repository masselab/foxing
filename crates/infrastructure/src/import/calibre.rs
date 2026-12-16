use crate::archive::{extract_bounded, open_bounded_file, ArchiveLimits};
use crate::reader::oversized_reader_document;
use crate::storage::local_fs::fingerprint_local_file;
use crate::text::{html_to_plain_text, spaces_for_control_characters};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    validated_title, BookFileRepository, BookFormat, BookRegistration, BookRepository, ByteStream,
    CalibreImportReport, CalibreLibraryImporter, Classification, ContributorList, ContributorName,
    ContributorRole, DomainError, FileFingerprint, FileStorage, Identifier, LanguageCode,
    LibraryUnitOfWork, NewBookFile, PartialDate, Publication, SeriesIndex, SeriesPlacement,
    TagList, BYLINE_SEPARATOR, MAX_COVER_BYTES, MAX_READER_DOCUMENT_BYTES,
};
use futures_util::{StreamExt, TryStreamExt};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;
use std::collections::HashSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use tempfile::tempdir;
use tokio::io::AsyncReadExt;
use tokio_util::codec::{BytesCodec, FramedRead};
use uuid::Uuid;

const ZIP_LOCAL_HEADER_MAGIC: &[u8; 4] = b"PK\x03\x04";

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

fn extract_calibre_archive(archive_path: &Path, target_dir: &Path) -> Result<PathBuf, DomainError> {
    let mut archive = open_bounded_file(archive_path, ArchiveLimits::CALIBRE_LIBRARY)?;
    extract_bounded(&mut archive, target_dir, ArchiveLimits::CALIBRE_LIBRARY)?;
    find_calibre_root(target_dir)
        .ok_or_else(|| DomainError::ValidationError("Archive does not contain metadata.db".into()))
}

fn starts_with_zip_header(path: &Path) -> Result<bool, DomainError> {
    let mut header = [0u8; 4];
    let file = std::fs::File::open(path).map_err(|e| {
        DomainError::StorageError(format!(
            "Cannot open uploaded file '{}': {e}",
            path.display()
        ))
    })?;
    let read = file
        .take(header.len() as u64)
        .read(&mut header)
        .map_err(|e| DomainError::StorageError(format!("Cannot read uploaded file header: {e}")))?;
    Ok(read == header.len() && &header == ZIP_LOCAL_HEADER_MAGIC)
}

fn extract_if_archive(
    uploaded_file: &Path,
    declared_archive: bool,
    extraction_dir: &Path,
) -> Result<Option<PathBuf>, DomainError> {
    if declared_archive || starts_with_zip_header(uploaded_file)? {
        extract_calibre_archive(uploaded_file, extraction_dir).map(Some)
    } else {
        Ok(None)
    }
}

async fn fingerprint_source(source: &Path) -> Result<FileFingerprint, DomainError> {
    let source = source.to_path_buf();
    tokio::task::spawn_blocking(move || fingerprint_local_file(&source))
        .await
        .map_err(|e| DomainError::StorageError(format!("Hashing task failed: {e}")))?
}

async fn source_stream(source: &Path, max_bytes: u64) -> Result<ByteStream<'static>, DomainError> {
    let file = tokio::fs::File::open(source).await.map_err(|e| {
        DomainError::StorageError(format!("Cannot read '{}': {e}", source.display()))
    })?;
    Ok(FramedRead::new(file.take(max_bytes), BytesCodec::new())
        .map_ok(|bytes| bytes.freeze())
        .boxed())
}

struct ConfinedLibrary {
    root: PathBuf,
}

impl ConfinedLibrary {
    fn open(library_dir: &Path) -> Result<Self, DomainError> {
        let root = std::fs::canonicalize(library_dir).map_err(|e| {
            DomainError::StorageError(format!(
                "Calibre library folder '{}' is not accessible: {e}",
                library_dir.display()
            ))
        })?;
        Ok(Self { root })
    }

    fn book_dir(&self, relative_dir: &str) -> Option<PathBuf> {
        is_plain_relative_path(Path::new(relative_dir)).then(|| self.root.join(relative_dir))
    }

    fn contained_file(&self, candidate: &Path) -> Option<PathBuf> {
        std::fs::canonicalize(candidate)
            .ok()
            .filter(|resolved| resolved.starts_with(&self.root) && resolved.is_file())
    }
}

fn is_plain_relative_path(path: &Path) -> bool {
    let mut components = path.components().peekable();
    components.peek().is_some() && components.all(|c| matches!(c, Component::Normal(_)))
}

fn is_plain_file_stem(name: &str) -> bool {
    let mut components = Path::new(name).components();
    !name.contains(['/', '\\'])
        && matches!(
            (components.next(), components.next()),
            (Some(Component::Normal(_)), None)
        )
}

fn not_a_calibre_database(error: sqlx::Error) -> DomainError {
    tracing::warn!("Rejected a Calibre database that cannot be read: {error}");
    DomainError::ValidationError(
        "The file is not a readable Calibre metadata.db database".to_string(),
    )
}

fn import_failure_reason(calibre_id: i64, title: &str, error: &DomainError) -> String {
    match error {
        DomainError::ValidationError(message)
        | DomainError::Conflict(message)
        | DomainError::TooLarge(message)
        | DomainError::UnusableMetadata(message)
        | DomainError::ExtractionError(message) => {
            format!("Book ID {calibre_id} ('{title}'): {message}")
        }
        DomainError::InvalidInput(problem) => {
            format!("Book ID {calibre_id} ('{title}'): {problem}")
        }
        other => {
            tracing::warn!("Calibre import of book {calibre_id} failed: {other}");
            format!("Book ID {calibre_id} ('{title}'): its files could not be read or stored")
        }
    }
}

fn readable(error: DomainError) -> String {
    match error {
        DomainError::ValidationError(reason) => reason,
        DomainError::InvalidInput(problem) => problem.to_string(),
        other => other.to_string(),
    }
}

fn calibre_added_at(timestamp: Option<&str>) -> Result<Option<DateTime<Utc>>, String> {
    timestamp
        .map(|timestamp| {
            DateTime::parse_from_str(timestamp, "%Y-%m-%d %H:%M:%S%.f%:z")
                .or_else(|_| DateTime::parse_from_rfc3339(timestamp))
                .map(|added_at| added_at.with_timezone(&Utc))
                .map_err(|_| format!("its added date '{timestamp}' cannot be read"))
        })
        .transpose()
}

fn calibre_contributors(authors_json: &str) -> Result<ContributorList, String> {
    let authors: Vec<(String, Option<String>)> = serde_json::from_str(authors_json)
        .map_err(|_| "its author list cannot be read".to_string())?;
    let contributors = authors
        .iter()
        .map(|(name, sort_name)| {
            ContributorName::new(
                &name.replace('|', ","),
                sort_name
                    .as_deref()
                    .map(|sort| sort.replace('|', ","))
                    .as_deref(),
                ContributorRole::Author,
            )
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(readable)?;
    ContributorList::new(contributors).map_err(|_| "missing or empty author".to_string())
}

fn calibre_classification(
    series: Option<(String, Option<String>)>,
    series_index: Option<f64>,
    tags_json: &str,
) -> Result<Classification, String> {
    let tags: Vec<String> =
        serde_json::from_str(tags_json).map_err(|_| "its tag list cannot be read".to_string())?;
    let series = series
        .map(|(name, sort_name)| {
            SeriesIndex::new(series_index.unwrap_or(1.0))
                .and_then(|index| SeriesPlacement::new(&name.replace('|', ","), index))
                .and_then(|placement| placement.with_sort_name(sort_name.as_deref()))
        })
        .transpose()
        .map_err(readable)?;
    Ok(Classification {
        series,
        tags: TagList::new(tags.iter().map(|tag| tag.replace('|', ","))).map_err(readable)?,
    })
}

const CALIBRE_UNDEFINED_DATE: &str = "0101-01-01";
const CALIBRE_UUID_SCHEME: &str = "calibre";

fn single_existing_book(located: &[LocatedFile]) -> Option<Uuid> {
    let first = located.first()?.existing_book?;
    located
        .iter()
        .all(|file| file.existing_book == Some(first))
        .then_some(first)
}

struct CalibrePublication {
    publisher: Option<String>,
    pubdate: Option<String>,
    languages_json: String,
    identifiers_json: String,
    uuid: Option<String>,
}

impl CalibrePublication {
    fn publication(&self) -> Result<Publication, String> {
        let languages: Vec<String> = serde_json::from_str(&self.languages_json)
            .map_err(|_| "its language list cannot be read".to_string())?;
        let identifiers: Vec<(String, String)> = serde_json::from_str(&self.identifiers_json)
            .map_err(|_| "its identifier list cannot be read".to_string())?;
        let published = self
            .pubdate
            .as_deref()
            .filter(|date| !date.starts_with(CALIBRE_UNDEFINED_DATE))
            .map(PartialDate::parse)
            .transpose()
            .map_err(readable)?;
        let identifiers = identifiers
            .iter()
            .map(|(scheme, value)| (scheme.as_str(), value.as_str()))
            .chain(self.uuid.as_deref().map(|uuid| (CALIBRE_UUID_SCHEME, uuid)))
            .map(|(scheme, value)| Identifier::new(scheme, value))
            .collect::<Result<Vec<_>, _>>()
            .map_err(readable)?;
        Publication::new(
            self.publisher.as_deref(),
            published,
            languages
                .iter()
                .map(|code| LanguageCode::parse(code))
                .collect::<Result<_, _>>()
                .map_err(readable)?,
            identifiers,
        )
        .map_err(readable)
    }
}

pub struct SqliteCalibreImporter {
    catalog: Arc<dyn LibraryUnitOfWork>,
    book_repo: Arc<dyn BookRepository>,
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
}

struct CalibreBookRow {
    calibre_id: i64,
    title: String,
    relative_dir: String,
    contributors: ContributorList,
    classification: Classification,
    publication: Publication,
    title_sort: Option<String>,
    description: Option<String>,
    added_at: Option<DateTime<Utc>>,
}

fn column_label(column: &str) -> String {
    match column {
        "path" => "folder".to_string(),
        "comment_text" => "description".to_string(),
        "authors_json" => "author list".to_string(),
        "tags_json" => "tag list".to_string(),
        "languages_json" => "language list".to_string(),
        "identifiers_json" => "identifier list".to_string(),
        "publisher_name" => "publisher".to_string(),
        "timestamp" => "added date".to_string(),
        "pubdate" => "publication date".to_string(),
        "title_sort" => "title sort".to_string(),
        other => other.replace('_', " "),
    }
}

fn cell<'r, T>(row: &'r SqliteRow, column: &str) -> Result<T, String>
where
    T: sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
{
    row.try_get(column).map_err(|_| {
        format!(
            "its {} is missing or has an unexpected type",
            column_label(column)
        )
    })
}

fn required_cell<'r, T>(row: &'r SqliteRow, column: &str) -> Result<T, String>
where
    T: sqlx::Decode<'r, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
{
    cell::<Option<T>>(row, column)?.ok_or_else(|| {
        format!(
            "its {} is missing or has an unexpected type",
            column_label(column)
        )
    })
}

impl CalibreBookRow {
    fn from_row(row: &SqliteRow) -> Result<Self, String> {
        let calibre_id: i64 = required_cell(row, "id")
            .map_err(|_| "A book has a missing or non-numeric ID".to_string())?;
        let early = |reason: String| format!("Book ID {calibre_id}: {reason}");
        let title: String = required_cell(row, "title").map_err(early)?;
        let title = title.trim().to_string();
        if title.is_empty() {
            return Err(format!("Book ID {calibre_id}: empty title"));
        }
        validated_title(&title)
            .map_err(|error| format!("Book ID {calibre_id}: {}", readable(error)))?;
        let about = |reason: String| format!("Book ID {calibre_id} ('{title}'): {reason}");
        let series_name: Option<String> = cell(row, "series_name").map_err(about)?;
        let comment_text: Option<String> = cell(row, "comment_text").map_err(about)?;
        let series = match series_name {
            Some(name) => Some((name, cell(row, "series_sort").map_err(about)?)),
            None => None,
        };
        Ok(Self {
            calibre_id,
            relative_dir: required_cell(row, "path").map_err(about)?,
            contributors: calibre_contributors(required_cell(row, "authors_json").map_err(about)?)
                .map_err(about)?,
            classification: calibre_classification(
                series,
                cell(row, "series_index").map_err(about)?,
                required_cell(row, "tags_json").map_err(about)?,
            )
            .map_err(about)?,
            publication: CalibrePublication {
                publisher: cell(row, "publisher_name").map_err(about)?,
                pubdate: cell(row, "pubdate").map_err(about)?,
                languages_json: required_cell(row, "languages_json").map_err(about)?,
                identifiers_json: required_cell(row, "identifiers_json").map_err(about)?,
                uuid: cell(row, "uuid").map_err(about)?,
            }
            .publication()
            .map_err(about)?,
            added_at: calibre_added_at(cell(row, "timestamp").map_err(about)?).map_err(about)?,
            title_sort: cell(row, "title_sort").map_err(about)?,
            description: comment_text
                .map(|c| spaces_for_control_characters(&html_to_plain_text(&c)))
                .filter(|c| !c.is_empty()),
            title,
        })
    }
}

struct LocatedFile {
    format: BookFormat,
    path: PathBuf,
    fingerprint: FileFingerprint,
    existing_book: Option<Uuid>,
}

struct BookSource<'a> {
    library: &'a ConfinedLibrary,
    dir: PathBuf,
}

enum BookOutcome {
    Imported {
        author_names: Vec<String>,
        files: usize,
    },
    Updated,
    Skipped(Option<String>),
}

impl SqliteCalibreImporter {
    pub fn new(
        catalog: Arc<dyn LibraryUnitOfWork>,
        book_repo: Arc<dyn BookRepository>,
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            catalog,
            book_repo,
            book_file_repo,
            file_storage,
        }
    }

    async fn is_already_imported(&self, row: &CalibreBookRow) -> Result<bool, DomainError> {
        let byline = row
            .contributors
            .items()
            .iter()
            .map(|contributor| contributor.name.as_str())
            .collect::<Vec<_>>()
            .join(BYLINE_SEPARATOR);
        Ok(self
            .book_repo
            .find_by_title_and_byline(&row.title, &byline)
            .await?
            .is_some())
    }

    async fn located_files(
        &self,
        pool: &sqlx::SqlitePool,
        row: &CalibreBookRow,
        source: &BookSource<'_>,
    ) -> Result<Vec<LocatedFile>, DomainError> {
        let data_rows = sqlx::query("SELECT format, name FROM data WHERE book = ? ORDER BY id ASC")
            .bind(row.calibre_id)
            .fetch_all(pool)
            .await
            .map_err(|e| DomainError::RepositoryError(format!("Cannot list formats: {e}")))?;

        let mut located = Vec::new();
        for data_row in data_rows {
            let (Ok(Some(format_name)), Ok(Some(data_name))) = (
                data_row.try_get::<Option<String>, _>("format"),
                data_row.try_get::<Option<String>, _>("name"),
            ) else {
                return Err(DomainError::ValidationError(
                    "a format entry is missing or not text".to_string(),
                ));
            };
            let Ok(format) = BookFormat::from_extension(&format_name) else {
                continue;
            };
            if !is_plain_file_stem(&data_name) {
                continue;
            }
            let candidates = [
                source
                    .dir
                    .join(format!("{data_name}.{}", format.extension())),
                source
                    .dir
                    .join(format!("{data_name}.{}", format_name.to_uppercase())),
            ];
            let Some(path) = candidates
                .into_iter()
                .find_map(|candidate| source.library.contained_file(&candidate))
            else {
                continue;
            };
            let fingerprint = fingerprint_source(&path).await?;
            if fingerprint.size_bytes == 0 {
                continue;
            }
            let existing_book = self
                .book_file_repo
                .find_by_digest(&fingerprint.digest)
                .await?
                .map(|file| file.book_id);
            located.push(LocatedFile {
                format,
                path,
                fingerprint,
                existing_book,
            });
        }
        Ok(located)
    }

    async fn stage_files(
        &self,
        located: Vec<LocatedFile>,
        book_dir: &str,
        title_file: &str,
        staged: &mut Vec<String>,
    ) -> Result<Vec<NewBookFile>, DomainError> {
        let mut files = Vec::new();
        for LocatedFile {
            format,
            path,
            fingerprint,
            ..
        } in located
        {
            let target = format!("{book_dir}/{title_file}.{}", format.extension());
            staged.push(target.clone());
            let copied = self
                .file_storage
                .save_file(
                    &target,
                    source_stream(&path, fingerprint.size_bytes + 1).await?,
                )
                .await?;
            if copied != fingerprint.size_bytes {
                return Err(DomainError::StorageError(format!(
                    "'{}' changed while it was being imported",
                    path.display()
                )));
            }
            if format == BookFormat::Epub {
                self.ensure_reader_can_open(&target).await?;
            }
            files.push(NewBookFile {
                format,
                file_path: target,
                size_bytes: fingerprint.size_bytes,
                digest: fingerprint.digest,
            });
        }
        Ok(files)
    }

    async fn refresh_book(
        &self,
        book_id: Uuid,
        row: CalibreBookRow,
    ) -> Result<BookOutcome, DomainError> {
        let mut book = self
            .book_repo
            .get_by_id(book_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;
        let calibre_uuid = |publication: &Publication| {
            publication
                .identifiers
                .iter()
                .find(|identifier| identifier.scheme == CALIBRE_UUID_SCHEME)
                .map(|identifier| identifier.value.clone())
        };
        if let (Some(stored), Some(incoming)) = (
            calibre_uuid(&book.publication),
            calibre_uuid(&row.publication),
        ) {
            if stored != incoming {
                return Ok(BookOutcome::Skipped(Some(format!(
                    "Book ID {} ('{}'): its files belong to another Calibre book already in the library",
                    row.calibre_id, row.title
                ))));
            }
        }
        book.update_metadata(row.title, row.description)?;
        book.sort_title_as(row.title_sort.as_deref())?;
        book.publication = row.publication;
        if let Some(added_at) = row.added_at {
            book.created_at = added_at;
        }
        self.catalog
            .revise_book(book, row.contributors, row.classification)
            .await?;
        Ok(BookOutcome::Updated)
    }

    async fn ensure_reader_can_open(&self, stored_epub: &str) -> Result<(), DomainError> {
        let local_path = self.file_storage.get_local_path(stored_epub)?;
        let oversized = tokio::task::spawn_blocking(move || oversized_reader_document(&local_path))
            .await
            .map_err(|e| {
                DomainError::StorageError(format!("Reader document check failed: {e}"))
            })??;
        match oversized {
            Some(document) => Err(DomainError::TooLarge(format!(
                "the EPUB document '{}' holds {} bytes of text; the reader opens documents up to {} MiB",
                document.entry_name,
                document.size_bytes,
                MAX_READER_DOCUMENT_BYTES / (1024 * 1024)
            ))),
            None => Ok(()),
        }
    }

    async fn stage_cover(
        &self,
        source: &BookSource<'_>,
        book_dir: &str,
        staged: &mut Vec<String>,
    ) -> Result<Option<String>, DomainError> {
        for extension in ["jpg", "jpeg", "png"] {
            let Some(candidate) = source
                .library
                .contained_file(&source.dir.join(format!("cover.{extension}")))
            else {
                continue;
            };
            let size_bytes = tokio::fs::metadata(&candidate)
                .await
                .map_err(|e| {
                    DomainError::StorageError(format!(
                        "Cannot read cover '{}': {e}",
                        candidate.display()
                    ))
                })?
                .len();
            if size_bytes > MAX_COVER_BYTES {
                return Err(DomainError::TooLarge(format!(
                    "cover.{extension} holds {size_bytes} bytes, covers are limited to {} MiB",
                    MAX_COVER_BYTES / (1024 * 1024)
                )));
            }
            let target = format!("{book_dir}/cover.{extension}");
            staged.push(target.clone());
            let copied = self
                .file_storage
                .save_file(
                    &target,
                    source_stream(&candidate, MAX_COVER_BYTES + 1).await?,
                )
                .await?;
            if copied != size_bytes {
                return Err(DomainError::StorageError(format!(
                    "Cover '{}' changed while it was being imported",
                    candidate.display()
                )));
            }
            return Ok(Some(target));
        }
        Ok(None)
    }

    async fn import_book(
        &self,
        pool: &sqlx::SqlitePool,
        library: &ConfinedLibrary,
        row: CalibreBookRow,
    ) -> Result<BookOutcome, DomainError> {
        let Some(source_dir) = library.book_dir(&row.relative_dir) else {
            return Ok(BookOutcome::Skipped(Some(format!(
                "Book ID {} ('{}'): its folder is not a plain path inside the Calibre library",
                row.calibre_id, row.title
            ))));
        };
        let source = BookSource {
            library,
            dir: source_dir,
        };
        let located = self.located_files(pool, &row, &source).await?;
        if let Some(book_id) = single_existing_book(&located) {
            return self.refresh_book(book_id, row).await;
        }
        let located: Vec<LocatedFile> = located
            .into_iter()
            .filter(|file| file.existing_book.is_none())
            .collect();
        if self.is_already_imported(&row).await? {
            return Ok(BookOutcome::Skipped(None));
        }
        let author_dir = self
            .file_storage
            .sanitize_path_component(row.contributors.first_credited_name())?;
        let title_file = self.file_storage.sanitize_path_component(&row.title)?;
        let author_path = format!("library/{author_dir}");
        let book_dir = match self
            .file_storage
            .claim_unique_directory(&format!("{author_path}/{title_file}"))
            .await
        {
            Ok(book_dir) => book_dir,
            Err(error) => {
                self.prune_author_directory(&author_path).await;
                return Err(error);
            }
        };
        let mut staged = Vec::new();
        let outcome = self
            .register_staged_book(&row, located, &source, &book_dir, &title_file, &mut staged)
            .await;
        if !matches!(outcome, Ok(BookOutcome::Imported { .. })) {
            self.discard(staged, &book_dir).await;
            self.prune_author_directory(&author_path).await;
        }
        outcome
    }

    async fn register_staged_book(
        &self,
        row: &CalibreBookRow,
        located: Vec<LocatedFile>,
        source: &BookSource<'_>,
        book_dir: &str,
        title_file: &str,
        staged: &mut Vec<String>,
    ) -> Result<BookOutcome, DomainError> {
        let files = self
            .stage_files(located, book_dir, title_file, staged)
            .await?;
        if files.is_empty() {
            return Ok(BookOutcome::Skipped(Some(format!(
                "Book ID {} ('{}'): no importable EPUB/PDF file (missing, empty or already in the library)",
                row.calibre_id, row.title
            ))));
        }
        let cover_path = self.stage_cover(source, book_dir, staged).await?;
        let file_count = files.len();
        let registered = self
            .catalog
            .register_book(BookRegistration {
                contributors: row.contributors.clone(),
                classification: row.classification.clone(),
                publication: row.publication.clone(),
                title_sort: row.title_sort.clone(),
                title: row.title.clone(),
                description: row.description.clone(),
                cover_path,
                added_at: row.added_at,
                files,
            })
            .await?;
        Ok(BookOutcome::Imported {
            author_names: registered
                .book
                .contributors
                .into_iter()
                .map(|contributor| contributor.author.name)
                .collect(),
            files: file_count,
        })
    }

    async fn prune_author_directory(&self, author_path: &str) {
        if let Err(error) = self
            .file_storage
            .prune_directory_if_empty(author_path)
            .await
        {
            tracing::warn!("Import rollback could not prune '{author_path}': {error}");
        }
    }

    async fn discard(&self, staged: Vec<String>, book_dir: &str) {
        for path in staged.into_iter().rev() {
            if let Err(error) = self.file_storage.delete_file(&path).await {
                tracing::warn!("Import rollback could not delete '{path}': {error}");
            }
        }
        if let Err(error) = self.file_storage.remove_empty_directory(book_dir).await {
            tracing::warn!("Import rollback could not remove '{book_dir}': {error}");
        }
    }
}

#[async_trait]
impl CalibreLibraryImporter for SqliteCalibreImporter {
    async fn import_from_path(
        &self,
        library_path: &Path,
    ) -> Result<CalibreImportReport, DomainError> {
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

        self.import_database(&db_path, &library_dir).await
    }

    async fn import_from_upload(
        &self,
        uploaded_file: &Path,
        declared_archive: bool,
    ) -> Result<CalibreImportReport, DomainError> {
        let workspace = tempdir().map_err(|e| DomainError::StorageError(e.to_string()))?;
        let extraction_dir = workspace.path().to_path_buf();
        let uploaded = uploaded_file.to_path_buf();
        let calibre_root = tokio::task::spawn_blocking(move || {
            extract_if_archive(&uploaded, declared_archive, &extraction_dir)
        })
        .await
        .map_err(|e| DomainError::StorageError(format!("Archive extraction task failed: {e}")))??;

        match calibre_root {
            Some(root) => self.import_from_path(&root).await,
            None => self.import_database(uploaded_file, workspace.path()).await,
        }
    }
}

impl SqliteCalibreImporter {
    async fn import_database(
        &self,
        db_path: &Path,
        library_dir: &Path,
    ) -> Result<CalibreImportReport, DomainError> {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(db_path)
                    .read_only(true),
            )
            .await
            .map_err(not_a_calibre_database)?;

        let library = ConfinedLibrary::open(library_dir)?;
        let mut report = CalibreImportReport::default();
        let mut imported_authors = HashSet::new();

        let book_rows = sqlx::query(
            r#"
            SELECT 
                b.id,
                b.title,
                b.path,
                b.has_cover,
                b.sort AS title_sort,
                b.pubdate,
                b.uuid,
                b.timestamp,
                (
                    SELECT p.name
                    FROM books_publishers_link bpl
                    JOIN publishers p ON bpl.publisher = p.id
                    WHERE bpl.book = b.id
                    LIMIT 1
                ) as publisher_name,
                (
                    SELECT json_group_array(l.lang_code ORDER BY bll.item_order, bll.id)
                    FROM books_languages_link bll
                    JOIN languages l ON bll.lang_code = l.id
                    WHERE bll.book = b.id
                ) as languages_json,
                (
                    SELECT json_group_array(json_array(i.type, i.val) ORDER BY i.id)
                    FROM identifiers i
                    WHERE i.book = b.id
                ) as identifiers_json,
                (
                    SELECT json_group_array(json_array(a.name, a.sort) ORDER BY bal.id)
                    FROM books_authors_link bal
                    JOIN authors a ON bal.author = a.id
                    WHERE bal.book = b.id
                ) as authors_json,
                (
                    SELECT s.name
                    FROM books_series_link bsl
                    JOIN series s ON bsl.series = s.id
                    WHERE bsl.book = b.id
                    LIMIT 1
                ) as series_name,
                (
                    SELECT s.sort
                    FROM books_series_link bsl
                    JOIN series s ON bsl.series = s.id
                    WHERE bsl.book = b.id
                    LIMIT 1
                ) as series_sort,
                b.series_index,
                (
                    SELECT json_group_array(t.name ORDER BY t.name)
                    FROM books_tags_link btl
                    JOIN tags t ON btl.tag = t.id
                    WHERE btl.book = b.id
                ) as tags_json,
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
        .map_err(not_a_calibre_database)?;

        for b_row in book_rows {
            let row = match CalibreBookRow::from_row(&b_row) {
                Ok(row) => row,
                Err(reason) => {
                    report.errors.push(reason);
                    report.books_skipped += 1;
                    continue;
                }
            };
            let calibre_id = row.calibre_id;
            let title = row.title.clone();

            match self.import_book(&pool, &library, row).await {
                Ok(BookOutcome::Imported {
                    author_names,
                    files,
                }) => {
                    report.books_imported += 1;
                    report.files_imported += files;
                    imported_authors.extend(author_names);
                }
                Ok(BookOutcome::Updated) => {
                    report.books_updated += 1;
                }
                Ok(BookOutcome::Skipped(reason)) => {
                    report.books_skipped += 1;
                    report.errors.extend(reason);
                }
                Err(error) => {
                    report.books_skipped += 1;
                    report
                        .errors
                        .push(import_failure_reason(calibre_id, &title, &error));
                }
            }
        }

        report.authors_imported = imported_authors.len();
        Ok(report)
    }
}
