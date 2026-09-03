use application::{
    DownloadBookUseCase, GetBookCoverUseCase, GetPluginConfigUseCase, ListPluginsUseCase,
    SavePluginConfigUseCase, SearchBooksUseCase, UploadBookUseCase,
};
use domain::{BookRepository, FileStorage};
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub upload_use_case: Arc<UploadBookUseCase>,
    pub download_use_case: Arc<DownloadBookUseCase>,
    pub search_books_use_case: Arc<SearchBooksUseCase>,
    pub get_book_cover_use_case: Arc<GetBookCoverUseCase>,
    pub list_plugins_use_case: Arc<ListPluginsUseCase>,
    pub get_plugin_config_use_case: Arc<GetPluginConfigUseCase>,
    pub save_plugin_config_use_case: Arc<SavePluginConfigUseCase>,
    pub file_storage: Arc<dyn FileStorage>,
    pub book_repo: Arc<dyn BookRepository>,
}

