use application::{
    AuthenticateUserUseCase, CompressBookUseCase, CreateDeviceUseCase, CreateUserUseCase,
    DeleteDeviceUseCase, DeletePluginUseCase, DownloadBookUseCase, GenerateOpdsFeedUseCase,
    GetBookCoverUseCase, GetPluginConfigUseCase, GetSmtpConfigUseCase, ImportCalibreUseCase,
    InstallPluginUseCase, ListDevicesUseCase, ListPluginsUseCase, PluginRegistry,
    ReadBookChapterUseCase, SavePluginConfigUseCase, SaveSmtpConfigUseCase, SearchBooksUseCase,
    SendBookToDeviceUseCase, TestSmtpConnectionUseCase, UpdateBookMetadataUseCase, UploadBookUseCase,
    GetBookResourceUseCase,
};
use domain::{
    AuthorRepository, BookFileRepository, BookRepository, DeviceDeliveryService, DeviceRepository,
    FileStorage, PluginConfigRepository, SmtpConfigRepository, UserRepository,
};
use infrastructure::auth::Sha256PasswordHasher;
use infrastructure::compressor::EpubCompressor;
use infrastructure::delivery::{LocalDeviceDeliveryService, SmtpDeviceDeliveryService};
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry, PdfExtractor};
use infrastructure::import::SqliteCalibreImporter;
use infrastructure::plugins::{discover_external_plugins, FsPluginInstaller};
use infrastructure::reader::EpubContentReader;
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqliteDeviceRepository, SqlitePluginConfigRepository, SqliteSmtpConfigRepository,
    SqliteUserRepository,
};
use infrastructure::storage::LocalFileStorage;
use std::env;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use web::routes::app_router;
use web::state::AppState;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,web=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let db_url = env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://library.db?mode=rwc".to_string());
    let library_dir = env::var("LIBRARY_PATH").unwrap_or_else(|_| "./library".to_string());
    let port: u16 = env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);

    tracing::info!("Initializing SQLite database at '{}'...", db_url);
    let pool = init_sqlite_pool(&db_url).await?;

    tracing::info!("Initializing local file storage at '{}'...", library_dir);
    let file_storage = Arc::new(LocalFileStorage::new(&library_dir)) as Arc<dyn FileStorage>;

    let author_repo = Arc::new(SqliteAuthorRepository::new(pool.clone())) as Arc<dyn AuthorRepository>;
    let book_repo = Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let file_repo = Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
    let plugin_config_repo = Arc::new(SqlitePluginConfigRepository::new(pool.clone())) as Arc<dyn PluginConfigRepository>;

    let plugins_dir = env::var("PLUGINS_PATH").unwrap_or_else(|_| "./plugins".to_string());
    tracing::info!("Discovering external plugins in '{}'...", plugins_dir);
    let plugin_registry = PluginRegistry::new();
    let external_plugins = discover_external_plugins(std::path::Path::new(&plugins_dir))?;
    if external_plugins.is_empty() {
        tracing::info!("No external plugins found in '{}'.", plugins_dir);
    } else {
        for plugin in external_plugins {
            tracing::info!("Loaded external plugin: {} ({})", plugin.id(), plugin.metadata().name);
            plugin_registry.register_preprocessor(plugin);
        }
    }
    let plugin_registry = Arc::new(plugin_registry);

    let mut extractor_registry = MetadataExtractorRegistry::new();
    extractor_registry.register(Arc::new(EpubExtractor::new()));
    extractor_registry.register(Arc::new(PdfExtractor::new()));
    let extractor_service = Arc::new(extractor_registry);

    let upload_use_case = Arc::new(
        UploadBookUseCase::new(
            author_repo.clone(),
            book_repo.clone(),
            file_repo.clone(),
            file_storage.clone(),
            extractor_service,
        )
        .with_plugins(plugin_registry.clone(), plugin_config_repo.clone()),
    );
    let download_use_case = Arc::new(DownloadBookUseCase::new(file_repo.clone(), file_storage.clone()));
    let search_books_use_case = Arc::new(SearchBooksUseCase::new(book_repo.clone()));
    let get_book_cover_use_case = Arc::new(GetBookCoverUseCase::new(
        book_repo.clone(),
        file_storage.clone(),
    ));
    let list_plugins_use_case = Arc::new(ListPluginsUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let get_plugin_config_use_case = Arc::new(GetPluginConfigUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let save_plugin_config_use_case = Arc::new(SavePluginConfigUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
    ));
    let reader = Arc::new(EpubContentReader::new());
    let compressor = Arc::new(EpubCompressor::new());
    let read_book_chapter_use_case = Arc::new(ReadBookChapterUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        reader.clone(),
    ));
    let get_book_resource_use_case = Arc::new(GetBookResourceUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        reader,
    ));
    let compress_book_use_case = Arc::new(CompressBookUseCase::new(
        file_repo.clone(),
        file_storage.clone(),
        compressor,
    ));
    let update_book_metadata_use_case = Arc::new(UpdateBookMetadataUseCase::new(
        author_repo.clone(),
        book_repo.clone(),
    ));
    let generate_opds_feed_use_case = Arc::new(GenerateOpdsFeedUseCase::new(book_repo.clone()));

    let user_repo = Arc::new(SqliteUserRepository::new(pool.clone())) as Arc<dyn UserRepository>;
    let password_hasher = Arc::new(Sha256PasswordHasher::new());
    let authenticate_user_use_case = Arc::new(AuthenticateUserUseCase::new(
        user_repo.clone(),
        password_hasher.clone(),
    ));
    let create_user_use_case = Arc::new(CreateUserUseCase::new(
        user_repo.clone(),
        password_hasher,
    ));

    let smtp_config_repo = Arc::new(SqliteSmtpConfigRepository::new(pool.clone())) as Arc<dyn SmtpConfigRepository>;

    let local_delivery = Arc::new(LocalDeviceDeliveryService::new(
        std::path::Path::new(&library_dir).join("outgoing"),
    )) as Arc<dyn DeviceDeliveryService>;

    let smtp_delivery_service = Arc::new(SmtpDeviceDeliveryService::new(
        smtp_config_repo.clone(),
        Some(local_delivery),
    ));

    let send_book_to_device_use_case = Arc::new(SendBookToDeviceUseCase::new(
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
        smtp_delivery_service.clone(),
    ));

    let get_smtp_config_use_case = Arc::new(GetSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let save_smtp_config_use_case = Arc::new(SaveSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let test_smtp_connection_use_case = Arc::new(TestSmtpConnectionUseCase::new(
        smtp_config_repo.clone(),
        smtp_delivery_service,
    ));

    let device_repo = Arc::new(SqliteDeviceRepository::new(pool.clone())) as Arc<dyn DeviceRepository>;
    let list_devices_use_case = Arc::new(ListDevicesUseCase::new(device_repo.clone()));
    let create_device_use_case = Arc::new(CreateDeviceUseCase::new(device_repo.clone()));
    let delete_device_use_case = Arc::new(DeleteDeviceUseCase::new(device_repo.clone()));

    let plugin_installer = Arc::new(FsPluginInstaller::new(&plugins_dir));
    let install_plugin_use_case = Arc::new(InstallPluginUseCase::new(
        plugin_registry.clone(),
        plugin_installer.clone(),
    ));
    let delete_plugin_use_case = Arc::new(DeletePluginUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
        plugin_installer,
    ));

    let calibre_importer = Arc::new(SqliteCalibreImporter::new(
        author_repo.clone(),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
    ));
    let import_calibre_use_case = Arc::new(ImportCalibreUseCase::new(calibre_importer));

    let state = AppState {
        upload_use_case,
        download_use_case,
        search_books_use_case,
        get_book_cover_use_case,
        list_plugins_use_case,
        get_plugin_config_use_case,
        save_plugin_config_use_case,
        install_plugin_use_case,
        delete_plugin_use_case,
        read_book_chapter_use_case,
        compress_book_use_case,
        update_book_metadata_use_case,
        generate_opds_feed_use_case,
        authenticate_user_use_case,
        create_user_use_case,
        send_book_to_device_use_case,
        list_devices_use_case,
        create_device_use_case,
        delete_device_use_case,
        get_smtp_config_use_case,
        save_smtp_config_use_case,
        test_smtp_connection_use_case,
        import_calibre_use_case,
        get_book_resource_use_case,
        user_repo,
        file_storage,
        book_repo,
        file_repo: file_repo.clone(),
        device_repo,
        smtp_config_repo,
    };

    let app = app_router(state);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    tracing::info!("🚀 Ebook server running on http://127.0.0.1:{}", port);
    let listener = TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
