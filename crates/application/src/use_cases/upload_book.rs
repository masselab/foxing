use crate::plugins::PluginRegistry;
use crate::stored_bytes::read_prefix;
use domain::{
    BookFileRepository, BookFormat, BookPreprocessorResult, BookRegistration, BookSummary,
    ByteStream, Classification, ContributorList, ContributorName, DomainError, FileStorage,
    Identifier, LanguageCode, LibraryUnitOfWork, MetadataExtractorService, NewBookFile,
    PartialDate, PluginConfig, PluginConfigRepository, Publication, SeriesIndex, SeriesPlacement,
    TagList,
};
use std::sync::Arc;
use uuid::Uuid;

const HEADER_SAMPLE_BYTES: u64 = 1024;

enum StagedPath {
    File(String),
    Directory(String),
    SharedDirectory(String),
}

pub struct UploadBookUseCase {
    catalog: Arc<dyn LibraryUnitOfWork>,
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
    extractor_service: Arc<dyn MetadataExtractorService>,
    plugins: Option<(Arc<PluginRegistry>, Arc<dyn PluginConfigRepository>)>,
}

impl UploadBookUseCase {
    pub fn new(
        catalog: Arc<dyn LibraryUnitOfWork>,
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
        extractor_service: Arc<dyn MetadataExtractorService>,
    ) -> Self {
        Self {
            catalog,
            book_file_repo,
            file_storage,
            extractor_service,
            plugins: None,
        }
    }

    pub fn with_plugins(
        mut self,
        registry: Arc<PluginRegistry>,
        config_repo: Arc<dyn PluginConfigRepository>,
    ) -> Self {
        self.plugins = Some((registry, config_repo));
        self
    }

    pub async fn execute(
        &self,
        format: BookFormat,
        stream: ByteStream<'_>,
    ) -> Result<BookSummary, DomainError> {
        let mut staged = Vec::new();
        let outcome = self.ingest(format, stream, &mut staged).await;
        match outcome {
            Ok(summary) => Ok(summary),
            Err(error) => {
                self.discard(staged).await;
                Err(error)
            }
        }
    }

    async fn ingest(
        &self,
        format: BookFormat,
        stream: ByteStream<'_>,
        staged: &mut Vec<StagedPath>,
    ) -> Result<BookSummary, DomainError> {
        let temp_path = format!("tmp/{}.{}", Uuid::new_v4(), format.extension());
        staged.push(StagedPath::File(temp_path.clone()));
        if self.file_storage.save_file(&temp_path, stream).await? == 0 {
            return Err(DomainError::ValidationError(
                "Uploaded file is empty (0 bytes)".to_string(),
            ));
        }

        let (format, temp_path) = self.run_preprocessors(format, temp_path, staged).await?;

        let fingerprint = self.file_storage.fingerprint(&temp_path).await?;
        if self
            .book_file_repo
            .find_by_digest(&fingerprint.digest)
            .await?
            .is_some()
        {
            return Err(DomainError::Conflict(
                "This exact file is already in the library".to_string(),
            ));
        }

        let local_temp_path = self.file_storage.get_local_path(&temp_path)?;
        let metadata = self
            .extractor_service
            .extract(format, &local_temp_path)
            .await?;
        let contributors = ContributorList::new(
            metadata
                .contributors
                .iter()
                .map(|contributor| {
                    ContributorName::new(
                        &contributor.name,
                        contributor.sort_name.as_deref(),
                        contributor.role,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?,
        )?;
        let classification = Classification {
            series: metadata
                .series
                .as_ref()
                .map(|series| {
                    SeriesIndex::new(series.index.unwrap_or(1.0))
                        .and_then(|index| SeriesPlacement::new(&series.name, index))
                })
                .transpose()?,
            tags: TagList::new(&metadata.tags)?,
        };
        let publication = Publication::new(
            metadata.publisher.as_deref(),
            metadata
                .published
                .as_deref()
                .map(PartialDate::parse)
                .transpose()?,
            metadata
                .languages
                .iter()
                .map(|code| LanguageCode::parse(code))
                .collect::<Result<_, _>>()?,
            metadata
                .identifiers
                .iter()
                .map(|(scheme, value)| Identifier::new(scheme, value))
                .collect::<Result<_, _>>()?,
        )?;
        let author_dir = self
            .file_storage
            .sanitize_path_component(contributors.first_credited_name())?;
        let title_file = self.file_storage.sanitize_path_component(&metadata.title)?;

        let author_path = format!("library/{author_dir}");
        staged.push(StagedPath::SharedDirectory(author_path.clone()));
        let book_dir = self
            .file_storage
            .claim_unique_directory(&format!("{author_path}/{title_file}"))
            .await?;
        staged.push(StagedPath::Directory(book_dir.clone()));

        let final_path = format!("{book_dir}/{title_file}.{}", format.extension());
        self.file_storage.move_file(&temp_path, &final_path).await?;
        staged.push(StagedPath::File(final_path.clone()));

        let cover_path = match metadata.cover_image {
            Some(cover) => {
                let cover_path = format!("{book_dir}/cover.{}", cover.extension);
                self.file_storage
                    .save_bytes(&cover_path, &cover.data)
                    .await?;
                staged.push(StagedPath::File(cover_path.clone()));
                Some(cover_path)
            }
            None => None,
        };

        let registered = self
            .catalog
            .register_book(BookRegistration {
                contributors,
                classification,
                publication,
                title: metadata.title,
                title_sort: metadata.title_sort,
                added_at: None,
                description: metadata.description,
                cover_path,
                files: vec![NewBookFile {
                    format,
                    file_path: final_path,
                    size_bytes: fingerprint.size_bytes,
                    digest: fingerprint.digest,
                }],
            })
            .await?;

        Ok(BookSummary {
            id: registered.book.id,
            title: registered.book.title,
            contributors: registered.book.contributors,
            series: registered.book.series,
            tags: registered.book.tags,
            publication: registered.book.publication,
            description: registered.book.description,
            cover_path: registered.book.cover_path,
            formats: registered.files.iter().map(|f| f.format).collect(),
            file_ids: registered.files.iter().map(|f| f.id).collect(),
            created_at: registered.book.created_at,
        })
    }

    async fn run_preprocessors(
        &self,
        mut format: BookFormat,
        mut temp_path: String,
        staged: &mut Vec<StagedPath>,
    ) -> Result<(BookFormat, String), DomainError> {
        let Some((registry, config_repo)) = &self.plugins else {
            return Ok((format, temp_path));
        };

        for preprocessor in registry.preprocessors()? {
            let (enabled, config) = config_repo
                .get_config(preprocessor.id())
                .await?
                .unwrap_or((true, PluginConfig::default()));
            let header_sample =
                read_prefix(self.file_storage.as_ref(), &temp_path, HEADER_SAMPLE_BYTES).await?;
            if !enabled || !preprocessor.can_handle(format, &header_sample) {
                continue;
            }

            let local_temp_path = self.file_storage.get_local_path(&temp_path)?;
            let processed_path = format!("{temp_path}.processed");
            staged.push(StagedPath::File(processed_path.clone()));
            let local_processed_path = self.file_storage.get_local_path(&processed_path)?;
            match preprocessor
                .process(format, &local_temp_path, &local_processed_path, &config)
                .await?
            {
                BookPreprocessorResult::Processed(_) => {
                    self.file_storage.delete_file(&temp_path).await?;
                    self.file_storage
                        .move_file(&processed_path, &temp_path)
                        .await?;
                }
                BookPreprocessorResult::Converted(_, converted_format) => {
                    let converted_path =
                        format!("tmp/{}.{}", Uuid::new_v4(), converted_format.extension());
                    staged.push(StagedPath::File(converted_path.clone()));
                    self.file_storage
                        .move_file(&processed_path, &converted_path)
                        .await?;
                    self.file_storage.delete_file(&temp_path).await?;
                    temp_path = converted_path;
                    format = converted_format;
                }
                BookPreprocessorResult::Untouched => {
                    self.file_storage.delete_file(&processed_path).await?;
                }
            }
        }
        Ok((format, temp_path))
    }

    async fn discard(&self, staged: Vec<StagedPath>) {
        for path in staged.into_iter().rev() {
            let outcome = match &path {
                StagedPath::File(file) => self.file_storage.delete_file(file).await,
                StagedPath::Directory(dir) => self.file_storage.remove_empty_directory(dir).await,
                StagedPath::SharedDirectory(dir) => {
                    self.file_storage.prune_directory_if_empty(dir).await
                }
            };
            if let Err(error) = outcome {
                tracing::warn!("Upload rollback could not clean a staged path: {error}");
            }
        }
    }
}
