use crate::delivery_limits::DeliveryGate;
use crate::delivery_tracker::DeliveryTracker;
use crate::hardcover_links::HardcoverLinks;
use crate::reader_limits::{ReaderGates, ReaderQuotas};
use crate::reader_positions::ReaderPositions;
use crate::security::SecurityConfig;
use crate::state::AppState;
use application::{
    AccountDirectoryUseCase, BootstrapAdminUseCase, LoginUseCase, LogoutUseCase,
    ResolveSessionUseCase,
};
use application::{
    AuthenticateUserUseCase, ChangeOwnPasswordUseCase, CompressBookUseCase, CreateDeviceUseCase,
    CreateUserUseCase, DeleteBookUseCase, DeleteDeviceUseCase, DeletePluginUseCase,
    DownloadBookUseCase, GenerateOpdsFeedUseCase, GetBookCoverUseCase, GetBookResourceUseCase,
    GetPluginConfigUseCase, GetSmtpConfigUseCase, ImportCalibreUseCase, InstallPluginUseCase,
    ListDevicesUseCase, ListPluginsUseCase, ManageAppPasswordsUseCase, ManageShelvesUseCase,
    ManageUsersUseCase, OnlineMetadataUseCase, PluginRegistry, ProxySignInUseCase,
    ReadBookChapterUseCase, ReadPdfPageUseCase, SavePluginConfigUseCase, SaveSmtpConfigUseCase,
    SearchBooksUseCase, SendBookToDeviceUseCase, SyncHardcoverUseCase, SyncKoreaderProgressUseCase,
    TestSmtpConnectionUseCase, TrackReadingStatusUseCase, TrackReadingUseCase,
    UpdateBookMetadataUseCase, UploadBookUseCase,
};
use domain::{
    AppPasswordRepository, BookFileRepository, BookRepository, DeviceDeliveryService,
    DeviceRepository, FileStorage, LibraryUnitOfWork, PluginConfigRepository,
    ReadingStatusRepository, SessionRepository, SessionTokenService, SmtpConfigRepository,
    SmtpTester, UserRepository,
};
use infrastructure::auth::{
    Argon2PasswordHasher, RandomAppPasswordGenerator, RandomSessionTokenService,
};
use infrastructure::compressor::EpubCompressor;
use infrastructure::crypto::{AppSecret, HmacSigner, SecretCipher};
use infrastructure::delivery::{LocalDeviceDeliveryService, SmtpDeviceDeliveryService};
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry, PdfExtractor};
use infrastructure::hardcover::{HardcoverConfig, HttpHardcoverGateway};
use infrastructure::import::{ConfinedImportRoot, SqliteCalibreImporter};
use infrastructure::online_metadata::OnlineMetadataConfig;
use infrastructure::pdf_pages::{HayroPdfRenderer, PdfPageLimits};
use infrastructure::plugins::FsPluginInstaller;
use infrastructure::reader::EpubContentReader;
use infrastructure::sqlite::{
    SqliteAppPasswordRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqliteCatalogIndexRepository, SqliteDeviceRepository, SqliteHardcoverAccountRepository,
    SqliteKoreaderProgressRepository, SqliteLibraryUnitOfWork, SqlitePluginConfigRepository,
    SqliteReadingRepository, SqliteReadingStatusRepository, SqliteSessionRepository,
    SqliteShelfRepository, SqliteSmtpConfigRepository, SqliteUserRepository,
};
use infrastructure::storage::LocalFileStorage;
use sqlx::SqlitePool;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryBackend {
    Smtp,
    LocalSpoolOnly,
}

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub library_dir: PathBuf,
    pub plugins_dir: PathBuf,
    pub islands_dir: PathBuf,
    pub delivery: DeliveryBackend,
    pub security: SecurityConfig,
    pub app_secret: AppSecret,
    pub reader_quotas: ReaderQuotas,
    pub online_metadata: OnlineMetadataConfig,
    pub hardcover: Option<HardcoverConfig>,
}

pub fn build_app_state(
    pool: SqlitePool,
    config: &AppConfig,
    plugin_registry: PluginRegistry,
) -> AppState {
    let file_storage = Arc::new(LocalFileStorage::new(&config.library_dir)) as Arc<dyn FileStorage>;
    let book_repo = Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let reading_status_repo = Arc::new(SqliteReadingStatusRepository::new(pool.clone()))
        as Arc<dyn ReadingStatusRepository>;
    let file_repo =
        Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
    let plugin_config_repo = Arc::new(SqlitePluginConfigRepository::new(pool.clone()))
        as Arc<dyn PluginConfigRepository>;
    let user_repo = Arc::new(SqliteUserRepository::new(pool.clone())) as Arc<dyn UserRepository>;
    let device_repo =
        Arc::new(SqliteDeviceRepository::new(pool.clone())) as Arc<dyn DeviceRepository>;
    let smtp_repo = Arc::new(SqliteSmtpConfigRepository::new(
        pool.clone(),
        SecretCipher::new(&config.app_secret, "smtp-password"),
    ));
    let smtp_config_repo = smtp_repo as Arc<dyn SmtpConfigRepository>;
    let session_repo =
        Arc::new(SqliteSessionRepository::new(pool.clone())) as Arc<dyn SessionRepository>;
    let session_tokens = Arc::new(RandomSessionTokenService::new()) as Arc<dyn SessionTokenService>;
    let app_password_repo =
        Arc::new(SqliteAppPasswordRepository::new(pool.clone())) as Arc<dyn AppPasswordRepository>;

    let library_catalog =
        Arc::new(SqliteLibraryUnitOfWork::new(pool.clone())) as Arc<dyn LibraryUnitOfWork>;
    let plugin_registry = Arc::new(plugin_registry);

    let mut extractor_registry = MetadataExtractorRegistry::new();
    extractor_registry.register(Arc::new(EpubExtractor::new()));
    extractor_registry.register(Arc::new(PdfExtractor::new()));
    let extractor_service = Arc::new(extractor_registry);

    let upload_use_case = Arc::new(
        UploadBookUseCase::new(
            library_catalog.clone(),
            file_repo.clone(),
            file_storage.clone(),
            extractor_service,
        )
        .with_plugins(plugin_registry.clone(), plugin_config_repo.clone()),
    );

    let reader = Arc::new(EpubContentReader::with_limits(config.reader_quotas.archive));
    let compressor = Arc::new(EpubCompressor::new());
    let password_hasher = Arc::new(Argon2PasswordHasher::new());

    let (delivery_service, smtp_tester): (Arc<dyn DeviceDeliveryService>, Arc<dyn SmtpTester>) =
        match config.delivery {
            DeliveryBackend::Smtp => {
                let smtp = Arc::new(SmtpDeviceDeliveryService::new(smtp_config_repo.clone()));
                (smtp.clone(), smtp)
            }
            DeliveryBackend::LocalSpoolOnly => {
                let local_spool = Arc::new(LocalDeviceDeliveryService::new(
                    config.library_dir.join("outgoing"),
                ));
                (local_spool.clone(), local_spool)
            }
        };

    let authenticate_user_use_case = Arc::new(AuthenticateUserUseCase::new(
        user_repo.clone(),
        password_hasher.clone(),
    ));
    let create_user_use_case = Arc::new(CreateUserUseCase::new(
        user_repo.clone(),
        password_hasher.clone(),
    ));

    let plugin_installer = Arc::new(FsPluginInstaller::new(&config.plugins_dir));
    let calibre_importer = Arc::new(SqliteCalibreImporter::new(
        library_catalog.clone(),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
    ));

    let online_metadata_use_case = Arc::new(OnlineMetadataUseCase::new(
        config.online_metadata.providers(),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
    ));

    let read_book_chapter = Arc::new(ReadBookChapterUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        reader.clone(),
    ));
    AppState {
        upload_use_case,
        online_metadata_use_case,
        download_use_case: Arc::new(DownloadBookUseCase::new(
            file_repo.clone(),
            file_storage.clone(),
        )),
        search_books_use_case: Arc::new(SearchBooksUseCase::new(book_repo.clone())),
        get_book_cover_use_case: Arc::new(GetBookCoverUseCase::new(
            book_repo.clone(),
            file_storage.clone(),
        )),
        list_plugins_use_case: Arc::new(ListPluginsUseCase::new(
            plugin_registry.clone(),
            plugin_config_repo.clone(),
        )),
        get_plugin_config_use_case: Arc::new(GetPluginConfigUseCase::new(
            plugin_registry.clone(),
            plugin_config_repo.clone(),
        )),
        save_plugin_config_use_case: Arc::new(SavePluginConfigUseCase::new(
            plugin_registry.clone(),
            plugin_config_repo.clone(),
        )),
        install_plugin_use_case: Arc::new(InstallPluginUseCase::new(
            plugin_registry.clone(),
            plugin_installer.clone(),
        )),
        delete_plugin_use_case: Arc::new(DeletePluginUseCase::new(
            plugin_registry,
            plugin_config_repo,
            plugin_installer,
        )),
        track_reading_use_case: Arc::new(TrackReadingUseCase::new(
            Arc::new(SqliteReadingRepository::new(pool.clone())),
            reading_status_repo.clone(),
            read_book_chapter.clone(),
        )),
        read_book_chapter_use_case: read_book_chapter,
        read_pdf_page_use_case: Arc::new(ReadPdfPageUseCase::new(
            file_repo.clone(),
            file_storage.clone(),
            Arc::new(HayroPdfRenderer::new(PdfPageLimits::DEFAULT)),
        )),
        get_book_resource_use_case: Arc::new(GetBookResourceUseCase::new(
            file_repo.clone(),
            file_storage.clone(),
            reader.clone(),
        )),
        content_reader: reader,
        compress_book_use_case: Arc::new(CompressBookUseCase::new(
            file_repo.clone(),
            file_storage.clone(),
            compressor,
        )),
        update_book_metadata_use_case: Arc::new(UpdateBookMetadataUseCase::new(
            library_catalog.clone(),
            book_repo.clone(),
        )),
        delete_book_use_case: Arc::new(DeleteBookUseCase::new(
            library_catalog.clone(),
            file_storage.clone(),
        )),
        generate_opds_feed_use_case: Arc::new(GenerateOpdsFeedUseCase::new(
            book_repo.clone(),
            Arc::new(SqliteCatalogIndexRepository::new(pool.clone())),
        )),
        authenticate_user_use_case: authenticate_user_use_case.clone(),
        create_user_use_case: create_user_use_case.clone(),
        manage_app_passwords_use_case: Arc::new(ManageAppPasswordsUseCase::new(
            app_password_repo.clone(),
            user_repo.clone(),
            Arc::new(RandomAppPasswordGenerator::new()),
        )),
        sync_koreader_progress_use_case: Arc::new(SyncKoreaderProgressUseCase::new(Arc::new(
            SqliteKoreaderProgressRepository::new(pool.clone()),
        ))),
        manage_shelves_use_case: Arc::new(ManageShelvesUseCase::new(
            Arc::new(SqliteShelfRepository::new(pool.clone())),
            book_repo.clone(),
        )),
        hardcover_sync_use_case: config.hardcover.as_ref().and_then(|hardcover| {
            match HttpHardcoverGateway::new(hardcover) {
                Ok(gateway) => Some(Arc::new(SyncHardcoverUseCase::new(
                    Arc::new(gateway),
                    Arc::new(SqliteHardcoverAccountRepository::new(
                        pool.clone(),
                        SecretCipher::new(&config.app_secret, "hardcover-tokens"),
                    )),
                ))),
                Err(error) => {
                    tracing::error!("Hardcover sync disabled: {error}");
                    None
                }
            }
        }),
        hardcover_links: Arc::new(HardcoverLinks::default()),
        track_reading_status_use_case: Arc::new(TrackReadingStatusUseCase::new(
            reading_status_repo,
            book_repo.clone(),
        )),
        manage_users_use_case: Arc::new(ManageUsersUseCase::new(
            user_repo.clone(),
            session_repo.clone(),
            app_password_repo,
            password_hasher.clone(),
            create_user_use_case.clone(),
        )),
        change_own_password_use_case: Arc::new(ChangeOwnPasswordUseCase::new(
            authenticate_user_use_case.clone(),
            user_repo.clone(),
            password_hasher,
            session_repo.clone(),
            session_tokens.clone(),
        )),
        proxy_sign_in_use_case: Arc::new(ProxySignInUseCase::new(
            user_repo.clone(),
            session_repo.clone(),
            session_tokens.clone(),
            config.security.session_ttl,
        )),
        login_use_case: Arc::new(LoginUseCase::new(
            authenticate_user_use_case,
            session_repo.clone(),
            session_tokens.clone(),
            config.security.session_ttl,
        )),
        resolve_session_use_case: Arc::new(ResolveSessionUseCase::new(
            session_repo.clone(),
            session_tokens.clone(),
        )),
        logout_use_case: Arc::new(LogoutUseCase::new(session_repo, session_tokens)),
        bootstrap_admin_use_case: Arc::new(BootstrapAdminUseCase::new(create_user_use_case)),
        account_directory_use_case: Arc::new(AccountDirectoryUseCase::new(user_repo.clone())),
        security: Arc::new(config.security.clone()),
        islands_dir: Arc::new(config.islands_dir.clone()),
        reader_grant_signer: Arc::new(HmacSigner::new(&config.app_secret, "reader-grant")),
        reader_gates: ReaderGates::new(&config.reader_quotas),
        delivery_gate: DeliveryGate::new(&config.security.delivery),
        deliveries: DeliveryTracker::default(),
        reader_positions: Arc::new(ReaderPositions::default()),
        send_book_to_device_use_case: Arc::new(SendBookToDeviceUseCase::new(
            book_repo.clone(),
            file_repo.clone(),
            device_repo.clone(),
            file_storage.clone(),
            delivery_service,
        )),
        list_devices_use_case: Arc::new(ListDevicesUseCase::new(device_repo.clone())),
        create_device_use_case: Arc::new(CreateDeviceUseCase::new(device_repo.clone())),
        delete_device_use_case: Arc::new(DeleteDeviceUseCase::new(device_repo.clone())),
        get_smtp_config_use_case: Arc::new(GetSmtpConfigUseCase::new(smtp_config_repo.clone())),
        save_smtp_config_use_case: Arc::new(SaveSmtpConfigUseCase::new(smtp_config_repo.clone())),
        test_smtp_connection_use_case: Arc::new(TestSmtpConnectionUseCase::new(
            smtp_config_repo.clone(),
            smtp_tester,
        )),
        import_calibre_use_case: Arc::new(ImportCalibreUseCase::new(
            calibre_importer,
            Arc::new(ConfinedImportRoot::new(config.security.import_root.clone())),
            file_storage.clone(),
        )),
        user_repo,
        file_storage,
        book_repo,
        file_repo,
        device_repo,
        smtp_config_repo,
    }
}
