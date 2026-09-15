use application::{
    CompressBookUseCase, DownloadBookUseCase, GenerateOpdsFeedUseCase, GetBookCoverUseCase,
    GetPluginConfigUseCase, ListPluginsUseCase, ReadBookChapterUseCase, SavePluginConfigUseCase,
    SearchBooksUseCase, UpdateBookMetadataUseCase, UploadBookUseCase,
};
use domain::{BookFileRepository, BookRepository, FileStorage};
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
    pub read_book_chapter_use_case: Arc<ReadBookChapterUseCase>,
    pub compress_book_use_case: Arc<CompressBookUseCase>,
    pub update_book_metadata_use_case: Arc<UpdateBookMetadataUseCase>,
    pub generate_opds_feed_use_case: Arc<GenerateOpdsFeedUseCase>,
    pub file_storage: Arc<dyn FileStorage>,
    pub book_repo: Arc<dyn BookRepository>,
    pub file_repo: Arc<dyn BookFileRepository>,
}
