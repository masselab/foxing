use domain::{
    Book, BookFileRepository, BookRepository, CoverReference, DomainError, ExtractedCover,
    FileStorage, MetadataCandidate, MetadataProvider, MetadataQuery, MetadataSource,
    UpstreamFailure,
};
use futures_util::future::join_all;
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceOutcome {
    Candidates(Vec<MetadataCandidate>),
    Failed(UpstreamFailureReport),
}

#[derive(Debug, Serialize)]
pub struct UpstreamFailureReport {
    pub problem: domain::UpstreamProblem,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    pub detail: String,
}

#[derive(Debug, Serialize)]
pub struct SourceLookup {
    pub source: MetadataSource,
    #[serde(flatten)]
    pub outcome: SourceOutcome,
}

pub struct OnlineMetadataUseCase {
    providers: Vec<Arc<dyn MetadataProvider>>,
    book_repo: Arc<dyn BookRepository>,
    file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
}

fn parent_dir(path: &str) -> Option<&str> {
    path.rsplit_once('/')
        .map(|(dir, _)| dir)
        .filter(|dir| !dir.is_empty())
}

impl OnlineMetadataUseCase {
    pub fn new(
        providers: Vec<Arc<dyn MetadataProvider>>,
        book_repo: Arc<dyn BookRepository>,
        file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            providers,
            book_repo,
            file_repo,
            file_storage,
        }
    }

    pub async fn look_up(&self, query: &MetadataQuery) -> Result<Vec<SourceLookup>, DomainError> {
        let searches = self.providers.iter().map(|provider| async move {
            let outcome = match provider.search(query).await {
                Ok(candidates) => SourceOutcome::Candidates(candidates),
                Err(DomainError::Upstream(UpstreamFailure {
                    problem,
                    status,
                    detail,
                    ..
                })) => {
                    tracing::warn!("{} lookup failed: {detail}", provider.source().name());
                    SourceOutcome::Failed(UpstreamFailureReport {
                        problem,
                        status,
                        detail,
                    })
                }
                Err(other) => return Err(other),
            };
            Ok(SourceLookup {
                source: provider.source(),
                outcome,
            })
        });
        join_all(searches).await.into_iter().collect()
    }

    fn provider(&self, source: MetadataSource) -> Result<&Arc<dyn MetadataProvider>, DomainError> {
        self.providers
            .iter()
            .find(|provider| provider.source() == source)
            .ok_or_else(|| {
                DomainError::NotFound(format!("{} lookups are not enabled", source.name()))
            })
    }

    pub async fn cover(
        &self,
        source: MetadataSource,
        reference: &CoverReference,
    ) -> Result<ExtractedCover, DomainError> {
        self.provider(source)?.cover(reference).await
    }

    async fn book_dir(&self, book: &Book) -> Result<String, DomainError> {
        if let Some(dir) = book.cover_path.as_deref().and_then(parent_dir) {
            return Ok(dir.to_string());
        }
        let files = self.file_repo.get_by_book_id(book.id).await?;
        files
            .iter()
            .find_map(|file| parent_dir(&file.file_path))
            .map(str::to_string)
            .ok_or_else(|| DomainError::NotFound(format!("Book '{}' has no stored file", book.id)))
    }

    pub async fn apply_cover(
        &self,
        book_id: Uuid,
        source: MetadataSource,
        reference: &CoverReference,
    ) -> Result<Book, DomainError> {
        let mut book = self
            .book_repo
            .get_by_id(book_id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))?;
        let cover = self.cover(source, reference).await?;
        let dir = self.book_dir(&book).await?;
        let staged = format!("{dir}/cover.download");
        let target = format!("{dir}/cover.{}", cover.extension);
        self.file_storage.save_bytes(&staged, &cover.data).await?;
        if let Err(error) = self.file_storage.replace_file(&staged, &target).await {
            self.file_storage.delete_file(&staged).await?;
            return Err(error);
        }
        let previous = book.cover_path.replace(target.clone());
        self.book_repo.update(&book).await?;
        if let Some(previous) = previous.filter(|previous| *previous != target) {
            self.file_storage.delete_file(&previous).await?;
        }
        Ok(book)
    }
}
