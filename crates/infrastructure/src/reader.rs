use async_trait::async_trait;
use domain::{BookContentReader, DomainError, EpubChapter};
use epub::doc::EpubDoc;
use std::path::Path;

pub struct EpubContentReader;

impl EpubContentReader {
    pub fn new() -> Self {
        Self
    }
}

impl Default for EpubContentReader {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl BookContentReader for EpubContentReader {
    async fn read_chapter(
        &self,
        local_path: &Path,
        page_index: usize,
    ) -> Result<EpubChapter, DomainError> {
        let mut doc = EpubDoc::new(local_path).map_err(|e| {
            DomainError::ExtractionError(format!("Failed to open EPUB: {e}"))
        })?;

        let total_pages = doc.get_num_chapters();
        if total_pages == 0 {
            return Ok(EpubChapter {
                page_index: 0,
                total_pages: 0,
                title: doc.mdata("title").map(|t| t.value.clone()),
                html_content: String::new(),
            });
        }

        let target_page = page_index.min(total_pages.saturating_sub(1));
        doc.set_current_chapter(target_page);

        let html_content = doc
            .get_current_str()
            .map(|(c, _mime)| c)
            .unwrap_or_default();

        let title = doc.mdata("title").map(|t| t.value.clone());

        Ok(EpubChapter {
            page_index: target_page,
            total_pages,
            title,
            html_content,
        })
    }
}
