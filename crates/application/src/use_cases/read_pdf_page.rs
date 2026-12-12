use domain::{
    BookFile, BookFileRepository, BookFormat, DomainError, FileStorage, PdfPageRenderer,
    PdfPageSize, TocEntry,
};
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

pub const PDF_PAGE_WIDTHS: [u32; 4] = [480, 800, 1200, 1600];

pub struct ReadPdfPageUseCase {
    book_file_repo: Arc<dyn BookFileRepository>,
    file_storage: Arc<dyn FileStorage>,
    renderer: Arc<dyn PdfPageRenderer>,
}

impl ReadPdfPageUseCase {
    pub fn new(
        book_file_repo: Arc<dyn BookFileRepository>,
        file_storage: Arc<dyn FileStorage>,
        renderer: Arc<dyn PdfPageRenderer>,
    ) -> Self {
        Self {
            book_file_repo,
            file_storage,
            renderer,
        }
    }

    pub async fn page_sizes(&self, file_id: Uuid) -> Result<Vec<PdfPageSize>, DomainError> {
        let local_path = self.stored_pdf(file_id).await?;
        self.renderer.page_sizes(file_id, &local_path).await
    }

    pub async fn outline(&self, file_id: Uuid) -> Result<Vec<TocEntry>, DomainError> {
        let local_path = self.stored_pdf(file_id).await?;
        self.renderer.outline(file_id, &local_path).await
    }

    pub async fn render(
        &self,
        file_id: Uuid,
        page_index: usize,
        width_px: u32,
    ) -> Result<Arc<[u8]>, DomainError> {
        if !PDF_PAGE_WIDTHS.contains(&width_px) {
            return Err(DomainError::ValidationError(format!(
                "PDF pages are rendered {PDF_PAGE_WIDTHS:?} pixels wide, not {width_px}"
            )));
        }
        let local_path = self.stored_pdf(file_id).await?;
        self.renderer
            .render_page(file_id, &local_path, page_index, width_px)
            .await
    }

    pub fn evict_file(&self, file_id: Uuid) {
        self.renderer.evict_file(file_id);
    }

    async fn stored_pdf(&self, file_id: Uuid) -> Result<PathBuf, DomainError> {
        let file: BookFile = self
            .book_file_repo
            .get_by_id(file_id)
            .await?
            .ok_or_else(|| {
                DomainError::NotFound(format!("Book file with ID '{file_id}' not found"))
            })?;
        if file.format != BookFormat::Pdf {
            return Err(DomainError::ValidationError(
                "Page images are only rendered for PDF files".to_string(),
            ));
        }
        self.file_storage.get_local_path(&file.file_path)
    }
}
