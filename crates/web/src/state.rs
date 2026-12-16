use crate::delivery_limits::DeliveryGate;
use crate::delivery_tracker::DeliveryTracker;
use crate::hardcover_links::HardcoverLinks;
use crate::reader_limits::ReaderGates;
use crate::reader_positions::ReaderPositions;
use crate::security::SecurityConfig;
use application::{
    AccountDirectoryUseCase, BootstrapAdminUseCase, ChangeOwnPasswordUseCase, LoginUseCase,
    LogoutUseCase, ManageAppPasswordsUseCase, ManageShelvesUseCase, ManageUsersUseCase,
    OnlineMetadataUseCase, ProxySignInUseCase, ResolveSessionUseCase, SyncHardcoverUseCase,
    SyncKoreaderProgressUseCase, TrackReadingStatusUseCase, TrackReadingUseCase,
};
use application::{
    AuthenticateUserUseCase, CompressBookUseCase, CreateDeviceUseCase, CreateUserUseCase,
    DeleteBookUseCase, DeleteDeviceUseCase, DeletePluginUseCase, DownloadBookUseCase,
    GenerateOpdsFeedUseCase, GetBookCoverUseCase, GetBookResourceUseCase, GetPluginConfigUseCase,
    GetSmtpConfigUseCase, ImportCalibreUseCase, InstallPluginUseCase, ListDevicesUseCase,
    ListPluginsUseCase, ReadBookChapterUseCase, ReadPdfPageUseCase, SavePluginConfigUseCase,
    SaveSmtpConfigUseCase, SearchBooksUseCase, SendBookToDeviceUseCase, TestSmtpConnectionUseCase,
    UpdateBookMetadataUseCase, UploadBookUseCase,
};
use domain::{
    BookContentReader, BookFileRepository, BookRepository, DeviceRepository, FileStorage,
    MessageSigner, SmtpConfigRepository, UserRepository,
};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub upload_use_case: Arc<UploadBookUseCase>,
    pub online_metadata_use_case: Arc<OnlineMetadataUseCase>,
    pub download_use_case: Arc<DownloadBookUseCase>,
    pub search_books_use_case: Arc<SearchBooksUseCase>,
    pub get_book_cover_use_case: Arc<GetBookCoverUseCase>,
    pub list_plugins_use_case: Arc<ListPluginsUseCase>,
    pub get_plugin_config_use_case: Arc<GetPluginConfigUseCase>,
    pub save_plugin_config_use_case: Arc<SavePluginConfigUseCase>,
    pub install_plugin_use_case: Arc<InstallPluginUseCase>,
    pub delete_plugin_use_case: Arc<DeletePluginUseCase>,
    pub read_book_chapter_use_case: Arc<ReadBookChapterUseCase>,
    pub read_pdf_page_use_case: Arc<ReadPdfPageUseCase>,
    pub compress_book_use_case: Arc<CompressBookUseCase>,
    pub update_book_metadata_use_case: Arc<UpdateBookMetadataUseCase>,
    pub delete_book_use_case: Arc<DeleteBookUseCase>,
    pub generate_opds_feed_use_case: Arc<GenerateOpdsFeedUseCase>,
    pub authenticate_user_use_case: Arc<AuthenticateUserUseCase>,
    pub create_user_use_case: Arc<CreateUserUseCase>,
    pub manage_users_use_case: Arc<ManageUsersUseCase>,
    pub manage_app_passwords_use_case: Arc<ManageAppPasswordsUseCase>,
    pub manage_shelves_use_case: Arc<ManageShelvesUseCase>,
    pub sync_koreader_progress_use_case: Arc<SyncKoreaderProgressUseCase>,
    pub track_reading_use_case: Arc<TrackReadingUseCase>,
    pub track_reading_status_use_case: Arc<TrackReadingStatusUseCase>,
    pub hardcover_sync_use_case: Option<Arc<SyncHardcoverUseCase>>,
    pub hardcover_links: Arc<HardcoverLinks>,
    pub proxy_sign_in_use_case: Arc<ProxySignInUseCase>,
    pub change_own_password_use_case: Arc<ChangeOwnPasswordUseCase>,
    pub send_book_to_device_use_case: Arc<SendBookToDeviceUseCase>,
    pub list_devices_use_case: Arc<ListDevicesUseCase>,
    pub create_device_use_case: Arc<CreateDeviceUseCase>,
    pub delete_device_use_case: Arc<DeleteDeviceUseCase>,
    pub get_smtp_config_use_case: Arc<GetSmtpConfigUseCase>,
    pub save_smtp_config_use_case: Arc<SaveSmtpConfigUseCase>,
    pub test_smtp_connection_use_case: Arc<TestSmtpConnectionUseCase>,
    pub import_calibre_use_case: Arc<ImportCalibreUseCase>,
    pub get_book_resource_use_case: Arc<GetBookResourceUseCase>,
    pub content_reader: Arc<dyn BookContentReader>,
    pub user_repo: Arc<dyn UserRepository>,
    pub file_storage: Arc<dyn FileStorage>,
    pub book_repo: Arc<dyn BookRepository>,
    pub file_repo: Arc<dyn BookFileRepository>,
    pub device_repo: Arc<dyn DeviceRepository>,
    pub smtp_config_repo: Arc<dyn SmtpConfigRepository>,
    pub login_use_case: Arc<LoginUseCase>,
    pub resolve_session_use_case: Arc<ResolveSessionUseCase>,
    pub logout_use_case: Arc<LogoutUseCase>,
    pub bootstrap_admin_use_case: Arc<BootstrapAdminUseCase>,
    pub account_directory_use_case: Arc<AccountDirectoryUseCase>,
    pub security: Arc<SecurityConfig>,
    pub islands_dir: Arc<PathBuf>,
    pub reader_grant_signer: Arc<dyn MessageSigner>,
    pub reader_gates: ReaderGates,
    pub delivery_gate: DeliveryGate,
    pub deliveries: DeliveryTracker,
    pub reader_positions: Arc<ReaderPositions>,
}
