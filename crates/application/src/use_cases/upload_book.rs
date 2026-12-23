use crate::plugins::PluginRegistry;
use crate::stored_bytes::read_prefix;
use domain::{
    author_and_title_from_file_name, title_from_file_name, BookFileRepository, BookFormat,
    BookPreprocessorResult, BookRegistration, BookSummary, ByteStream, ContributorList,
    ContributorName, DomainError, ExtractedContributor, FileStorage, InputField, InputProblem,
    InvalidInput, LibraryUnitOfWork, MetadataExtractorService, NewBookFile, PluginConfig,
    PluginConfigRepository, UsableDetails,
};
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

const HEADER_SAMPLE_BYTES: u64 = 1024;

enum StagedPath {
    File(String),
    Directory(String),
    SharedDirectory(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct UploadedBook {
    #[serde(flatten)]
    pub book: BookSummary,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields_to_check: Vec<InputField>,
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
        file_name: &str,
        stream: ByteStream<'_>,
    ) -> Result<UploadedBook, DomainError> {
        let mut staged = Vec::new();
        let outcome = self.ingest(format, file_name, stream, &mut staged).await;
        match outcome {
            Ok(uploaded) => Ok(uploaded),
            Err(error) => {
                self.discard(staged).await;
                Err(error)
            }
        }
    }

    async fn ingest(
        &self,
        format: BookFormat,
        file_name: &str,
        stream: ByteStream<'_>,
        staged: &mut Vec<StagedPath>,
    ) -> Result<UploadedBook, DomainError> {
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
        let mut fields_to_check = Vec::new();
        if metadata.title.is_none() {
            fields_to_check.push(InputField::BookTitle);
        }
        if metadata.contributors.is_empty() {
            fields_to_check.push(InputField::Author);
        }
        let named_by_file = author_and_title_from_file_name(file_name)
            .filter(|_| metadata.title.is_none() && metadata.contributors.is_empty());
        let (title, credited) = match named_by_file {
            Some((author, title)) => (title, vec![ExtractedContributor::author(author)]),
            None => (
                metadata
                    .title
                    .clone()
                    .or_else(|| title_from_file_name(file_name))
                    .ok_or(DomainError::InvalidInput(InvalidInput::new(
                        InputField::BookTitle,
                        InputProblem::Empty,
                    )))?,
                metadata.contributors.clone(),
            ),
        };
        let contributors = ContributorList::new(
            credited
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
        let details = UsableDetails::of(&metadata)?;
        fields_to_check.extend(details.fields_left_out());
        let author_dir = self
            .file_storage
            .sanitize_path_component(contributors.directory_name())?;
        let title_file = self.file_storage.sanitize_path_component(&title)?;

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
                classification: details.classification,
                publication: details.publication,
                title,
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

        let book = BookSummary {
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
        };
        Ok(UploadedBook {
            book,
            fields_to_check,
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
