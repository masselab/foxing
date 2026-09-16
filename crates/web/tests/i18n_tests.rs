use application::{
    AuthenticateUserUseCase, CompressBookUseCase, CreateDeviceUseCase, CreateUserUseCase,
    DeleteDeviceUseCase, DownloadBookUseCase, GenerateOpdsFeedUseCase, GetBookCoverUseCase,
    GetPluginConfigUseCase, GetSmtpConfigUseCase, ListDevicesUseCase, ListPluginsUseCase,
    ReadBookChapterUseCase, SavePluginConfigUseCase, SaveSmtpConfigUseCase, SearchBooksUseCase,
    SendBookToDeviceUseCase, TestSmtpConnectionUseCase, UpdateBookMetadataUseCase, UploadBookUseCase,
};
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use domain::{
    AuthorRepository, BookFileRepository, BookRepository, DeviceRepository, FileStorage,
    SmtpConfig, SmtpConfigRepository, UserRepository,
};
use http_body_util::BodyExt;
use infrastructure::auth::Sha256PasswordHasher;
use infrastructure::compressor::EpubCompressor;
use infrastructure::delivery::LocalDeviceDeliveryService;
use infrastructure::extractors::{EpubExtractor, MetadataExtractorRegistry};
use infrastructure::reader::EpubContentReader;
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteAuthorRepository, SqliteBookFileRepository, SqliteBookRepository,
    SqliteDeviceRepository, SqlitePluginConfigRepository, SqliteSmtpConfigRepository,
    SqliteUserRepository,
};
use infrastructure::storage::LocalFileStorage;
use leptos::prelude::*;
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use web::components::devices_page::DevicesPage;
use web::components::layout::AppLayout;
use web::components::smtp_page::SmtpPage;
use web::i18n::Language;
use web::routes::app_router;
use web::state::AppState;

#[test]
fn test_language_enum_helpers() {
    assert_eq!(Language::from_code("fr"), Some(Language::Fr));
    assert_eq!(Language::from_code("FR"), Some(Language::Fr));
    assert_eq!(Language::from_code("fr-FR"), Some(Language::Fr));
    assert_eq!(Language::from_code("en"), Some(Language::En));
    assert_eq!(Language::from_code("EN"), Some(Language::En));
    assert_eq!(Language::from_code("en-US"), Some(Language::En));
    assert_eq!(Language::from_code("de"), None);

    assert_eq!(Language::Fr.as_str(), "fr");
    assert_eq!(Language::En.as_str(), "en");

    assert_eq!(Language::Fr.toggle(), Language::En);
    assert_eq!(Language::En.toggle(), Language::Fr);

    assert_eq!(Language::Fr.toggle_label(), "EN");
    assert_eq!(Language::En.toggle_label(), "FR");

    assert_eq!(Language::default(), Language::Fr);
}

#[test]
fn test_app_layout_bilingual_rendering() {
    let html_fr = view! {
        <AppLayout books=vec![] lang=Language::Fr />
    }
    .to_html();

    assert!(html_fr.contains("lang=\"fr\""));
    assert!(html_fr.contains("Ajouter un livre"));
    assert!(html_fr.contains("Votre bibliothèque est vide"));
    assert!(html_fr.contains("Paramètres"));
    assert!(html_fr.contains("Liseuse / Kindle"));
    assert!(html_fr.contains("Tous"));

    let html_en = view! {
        <AppLayout books=vec![] lang=Language::En />
    }
    .to_html();

    assert!(html_en.contains("lang=\"en\""));
    assert!(html_en.contains("Add a book"));
    assert!(html_en.contains("Your library is empty"));
    assert!(html_en.contains("Settings"));
    assert!(html_en.contains("E-reader / Kindle"));
    assert!(html_en.contains("All"));
}

#[test]
fn test_smtp_page_bilingual_rendering() {
    let empty_smtp: Option<SmtpConfig> = None;

    let html_fr = view! {
        <SmtpPage config=empty_smtp.clone() saved=false lang=Language::Fr />
    }
    .to_html();
    assert!(html_fr.contains("Paramètres du Serveur SMTP"));
    assert!(html_fr.contains("Enregistrer la configuration"));

    let html_en = view! {
        <SmtpPage config=empty_smtp saved=false lang=Language::En />
    }
    .to_html();
    assert!(html_en.contains("SMTP Server Settings"));
    assert!(html_en.contains("Save configuration"));
}

#[test]
fn test_devices_page_bilingual_rendering() {
    let html_fr = view! {
        <DevicesPage devices=vec![] lang=Language::Fr />
    }
    .to_html();
    assert!(html_fr.contains("Mes Liseuses"));
    assert!(html_fr.contains("Ajouter la liseuse"));

    let html_en = view! {
        <DevicesPage devices=vec![] lang=Language::En />
    }
    .to_html();
    assert!(html_en.contains("My E-Readers"));
    assert!(html_en.contains("Add e-reader"));
    assert!(html_en.contains("No e-readers registered"));
}

async fn setup_test_app() -> axum::Router {
    let dir = tempdir().unwrap();
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();

    let author_repo = Arc::new(SqliteAuthorRepository::new(pool.clone())) as Arc<dyn AuthorRepository>;
    let book_repo = Arc::new(SqliteBookRepository::new(pool.clone())) as Arc<dyn BookRepository>;
    let file_repo = Arc::new(SqliteBookFileRepository::new(pool.clone())) as Arc<dyn BookFileRepository>;
    let user_repo = Arc::new(SqliteUserRepository::new(pool.clone())) as Arc<dyn UserRepository>;
    let device_repo = Arc::new(SqliteDeviceRepository::new(pool.clone())) as Arc<dyn DeviceRepository>;
    let file_storage = Arc::new(LocalFileStorage::new(dir.path())) as Arc<dyn FileStorage>;

    let mut registry = MetadataExtractorRegistry::new();
    registry.register(Arc::new(EpubExtractor::new()));
    let extractor_service = Arc::new(registry);

    let upload_use_case = Arc::new(UploadBookUseCase::new(
        author_repo.clone(),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
        extractor_service,
    ));
    let download_use_case = Arc::new(DownloadBookUseCase::new(file_repo.clone(), file_storage.clone()));
    let search_books_use_case = Arc::new(SearchBooksUseCase::new(book_repo.clone()));
    let get_book_cover_use_case = Arc::new(GetBookCoverUseCase::new(book_repo.clone(), file_storage.clone()));

    let plugin_config_repo = Arc::new(SqlitePluginConfigRepository::new(pool.clone()));
    let plugin_registry = Arc::new(application::plugins::PluginRegistry::new());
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
    let get_book_resource_use_case = Arc::new(application::GetBookResourceUseCase::new(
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

    let password_hasher = Arc::new(Sha256PasswordHasher::new());
    let authenticate_user_use_case = Arc::new(AuthenticateUserUseCase::new(
        user_repo.clone(),
        password_hasher.clone(),
    ));
    let create_user_use_case = Arc::new(CreateUserUseCase::new(
        user_repo.clone(),
        password_hasher,
    ));

    let delivery_service = Arc::new(LocalDeviceDeliveryService::new(
        dir.path().join("outgoing"),
    ));
    let send_book_to_device_use_case = Arc::new(SendBookToDeviceUseCase::new(
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
        delivery_service.clone(),
    ));

    let list_devices_use_case = Arc::new(ListDevicesUseCase::new(device_repo.clone()));
    let create_device_use_case = Arc::new(CreateDeviceUseCase::new(device_repo.clone()));
    let delete_device_use_case = Arc::new(DeleteDeviceUseCase::new(device_repo.clone()));

    let smtp_config_repo = Arc::new(SqliteSmtpConfigRepository::new(pool.clone())) as Arc<dyn SmtpConfigRepository>;
    let get_smtp_config_use_case = Arc::new(GetSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let save_smtp_config_use_case = Arc::new(SaveSmtpConfigUseCase::new(smtp_config_repo.clone()));
    let test_smtp_connection_use_case = Arc::new(TestSmtpConnectionUseCase::new(
        smtp_config_repo.clone(),
        delivery_service.clone(),
    ));

    let plugin_installer = Arc::new(infrastructure::plugins::FsPluginInstaller::new(dir.path().join("plugins")));
    let install_plugin_use_case = Arc::new(application::use_cases::InstallPluginUseCase::new(
        plugin_registry.clone(),
        plugin_installer.clone(),
    ));
    let delete_plugin_use_case = Arc::new(application::use_cases::DeletePluginUseCase::new(
        plugin_registry.clone(),
        plugin_config_repo.clone(),
        plugin_installer,
    ));

    let calibre_importer = Arc::new(infrastructure::import::SqliteCalibreImporter::new(
        author_repo.clone(),
        book_repo.clone(),
        file_repo.clone(),
        file_storage.clone(),
    ));
    let import_calibre_use_case = Arc::new(application::ImportCalibreUseCase::new(calibre_importer));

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
        file_repo,
        device_repo,
        smtp_config_repo,
    };

    app_router(state)
}

#[tokio::test]
async fn test_set_language_endpoint_and_cookie_negotiation() {
    let app = setup_test_app().await;

    let req = Request::builder()
        .uri("/set-language?lang=en&return_to=/settings/devices")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    let location = res.headers().get(header::LOCATION).unwrap().to_str().unwrap();
    assert_eq!(location, "/settings/devices");

    let set_cookie = res.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie.contains("calibre_lang=en"));
    assert!(set_cookie.contains("Max-Age=31536000"));

    let req_en = Request::builder()
        .uri("/")
        .header(header::COOKIE, "calibre_lang=en")
        .body(Body::empty())
        .unwrap();
    let res_en = app.clone().oneshot(req_en).await.unwrap();
    assert_eq!(res_en.status(), StatusCode::OK);
    let body_en = res_en.into_body().collect().await.unwrap().to_bytes();
    let html_en = String::from_utf8(body_en.to_vec()).unwrap();
    assert!(html_en.contains("Add a book"));
    assert!(html_en.contains("Settings"));
    assert!(html_en.contains("lang=\"en\""));

    let req_fr = Request::builder()
        .uri("/")
        .header(header::COOKIE, "calibre_lang=fr")
        .body(Body::empty())
        .unwrap();
    let res_fr = app.clone().oneshot(req_fr).await.unwrap();
    assert_eq!(res_fr.status(), StatusCode::OK);
    let body_fr = res_fr.into_body().collect().await.unwrap().to_bytes();
    let html_fr = String::from_utf8(body_fr.to_vec()).unwrap();
    assert!(html_fr.contains("Ajouter un livre"));
    assert!(html_fr.contains("Paramètres"));
    assert!(html_fr.contains("lang=\"fr\""));
}
