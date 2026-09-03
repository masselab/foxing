use application::{DownloadBookUseCase, SearchBooksUseCase, UploadBookUseCase};
use domain::{BookRepository, FileStorage};
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub upload_use_case: Arc<UploadBookUseCase>,
    pub download_use_case: Arc<DownloadBookUseCase>,
    pub search_books_use_case: Arc<SearchBooksUseCase>,
    pub file_storage: Arc<dyn FileStorage>,
    pub book_repo: Arc<dyn BookRepository>,
}
