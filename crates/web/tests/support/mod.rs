#![allow(dead_code)]

pub mod calibre_library;
pub mod hardcover_service;
pub mod hostile_packages;
pub mod metadata_services;
pub mod reader_fixtures;
pub mod smtp_sink;

use application::PluginRegistry;
use axum::body::Body;
use axum::http::header::{ACCEPT_LANGUAGE, COOKIE, HOST};
use axum::http::{HeaderValue, Request};
use axum::middleware::map_request;
use axum::Router;
use domain::{AuthorRepository, UserRole};
use infrastructure::crypto::AppSecret;
use infrastructure::hardcover::HardcoverConfig;
use infrastructure::online_metadata::{
    OnlineLookupLimits, OnlineMetadataConfig, OnlineMetadataServices,
};
use infrastructure::sqlite::init_sqlite_pool;
use infrastructure::sqlite::SqliteAuthorRepository;
use sqlx::SqlitePool;
use std::sync::Arc;
use tempfile::TempDir;
use web::bootstrap::{build_app_state, AppConfig, DeliveryBackend};
use web::reader_limits::ReaderQuotas;
use web::routes::app_router;
use web::security::{session_token_from, SecurityConfig, SESSION_COOKIE};
use web::state::AppState;

pub struct TestApp {
    pub router: Router,
    pub anonymous_router: Router,
    pub state: AppState,
    pub pool: SqlitePool,
    pub author_repo: Arc<dyn AuthorRepository>,
    pub admin_session: Option<String>,
    pub dir: TempDir,
}

pub fn session_cookie(token: &str) -> String {
    format!("{SESSION_COOKIE}={token}")
}

fn with_session_cookie(router: Router, token: &str) -> Router {
    let session = session_cookie(token);
    router.layer(map_request(move |mut request: Request<Body>| {
        let session = session.clone();
        async move {
            let existing = request
                .headers()
                .get(COOKIE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string);
            let has_session = session_token_from(request.headers()).is_some();
            let merged = match existing {
                Some(cookies) if has_session => cookies,
                Some(cookies) => format!("{cookies}; {session}"),
                None => session,
            };
            request.headers_mut().insert(
                COOKIE,
                HeaderValue::from_str(&merged).expect("valid cookie header"),
            );
            request
        }
    }))
}

pub const TEST_HOST: &str = "localhost";

fn with_default_host(router: Router) -> Router {
    router.layer(map_request(|mut request: Request<Body>| async move {
        if !request.headers().contains_key(HOST) {
            request
                .headers_mut()
                .insert(HOST, HeaderValue::from_static(TEST_HOST));
        }
        request
    }))
}

fn with_accepted_language(router: Router, code: &'static str) -> Router {
    router.layer(map_request(move |mut request: Request<Body>| async move {
        request
            .headers_mut()
            .entry(ACCEPT_LANGUAGE)
            .or_insert(HeaderValue::from_static(code));
        request
    }))
}

pub const TEST_ADMIN_USERNAME: &str = "test_admin";
pub const TEST_ADMIN_PASSWORD: &str = "test-admin-password";

#[derive(Default)]
pub struct TestAppBuilder {
    plugin_registry: Option<PluginRegistry>,
    file_database: bool,
    language: Option<&'static str>,
    without_admin: bool,
    security: Option<SecurityConfig>,
    smtp_delivery: bool,
    reader_quotas: Option<ReaderQuotas>,
    online_metadata: Option<OnlineMetadataServices>,
    online_lookup_limits: Option<OnlineLookupLimits>,
    hardcover: Option<HardcoverConfig>,
}

impl TestAppBuilder {
    pub fn hardcover(mut self, config: HardcoverConfig) -> Self {
        self.hardcover = Some(config);
        self
    }

    pub fn plugin_registry(mut self, registry: PluginRegistry) -> Self {
        self.plugin_registry = Some(registry);
        self
    }

    pub fn without_admin(mut self) -> Self {
        self.without_admin = true;
        self
    }

    pub fn security(mut self, security: SecurityConfig) -> Self {
        self.security = Some(security);
        self
    }

    pub fn smtp_delivery(mut self) -> Self {
        self.smtp_delivery = true;
        self
    }

    pub fn reader_quotas(mut self, quotas: ReaderQuotas) -> Self {
        self.reader_quotas = Some(quotas);
        self
    }

    pub fn online_metadata(mut self, services: OnlineMetadataServices) -> Self {
        self.online_metadata = Some(services);
        self
    }

    pub fn online_lookup_limits(mut self, limits: OnlineLookupLimits) -> Self {
        self.online_lookup_limits = Some(limits);
        self
    }

    pub fn language(mut self, code: &'static str) -> Self {
        self.language = Some(code);
        self
    }

    pub fn file_database(mut self) -> Self {
        self.file_database = true;
        self
    }

    pub async fn build(self) -> TestApp {
        let dir = tempfile::tempdir().expect("create temp dir");
        let db_url = if self.file_database {
            format!("sqlite://{}?mode=rwc", dir.path().join("test.db").display())
        } else {
            "sqlite::memory:".to_string()
        };
        let pool = init_sqlite_pool(&db_url).await.expect("init sqlite pool");
        let config = AppConfig {
            library_dir: dir.path().to_path_buf(),
            plugins_dir: dir.path().join("plugins"),
            islands_dir: dir.path().join("islands-pkg"),
            delivery: if self.smtp_delivery {
                DeliveryBackend::Smtp
            } else {
                DeliveryBackend::LocalSpoolOnly
            },
            security: self.security.unwrap_or_default(),
            app_secret: AppSecret::from_passphrase("integration-test-secret-0123456789abcdef")
                .expect("valid test secret"),
            reader_quotas: self.reader_quotas.unwrap_or_default(),
            online_metadata: OnlineMetadataConfig::new(
                self.online_metadata.unwrap_or_default(),
                self.online_lookup_limits.unwrap_or_default(),
            )
            .expect("online metadata client"),
            hardcover: self.hardcover,
        };
        let state = build_app_state(
            pool.clone(),
            &config,
            self.plugin_registry.unwrap_or_default(),
        );
        let anonymous_router = with_default_host(app_router(state.clone()));
        let anonymous_router = match self.language {
            Some(code) => with_accepted_language(anonymous_router, code),
            None => anonymous_router,
        };
        let admin_session = if self.without_admin {
            None
        } else {
            state
                .create_user_use_case
                .execute(TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD, UserRole::Admin)
                .await
                .expect("create test admin");
            let issued = state
                .login_use_case
                .execute(TEST_ADMIN_USERNAME, TEST_ADMIN_PASSWORD)
                .await
                .expect("log test admin in");
            Some(issued.token.as_str().to_string())
        };
        let router = match &admin_session {
            Some(token) => with_session_cookie(anonymous_router.clone(), token),
            None => anonymous_router.clone(),
        };
        TestApp {
            anonymous_router,
            admin_session,
            router,
            state,
            author_repo: Arc::new(SqliteAuthorRepository::new(pool.clone())),
            pool,
            dir,
        }
    }
}

impl TestApp {
    pub fn builder() -> TestAppBuilder {
        TestAppBuilder::default()
    }

    pub async fn new() -> Self {
        Self::builder().build().await
    }

    pub async fn book_id_of(&self, file_id: uuid::Uuid) -> uuid::Uuid {
        let book_id: String = sqlx::query_scalar("SELECT book_id FROM book_files WHERE id = ?")
            .bind(file_id.to_string())
            .fetch_one(&self.pool)
            .await
            .expect("the uploaded file belongs to a book");
        uuid::Uuid::parse_str(&book_id).expect("book ids are UUIDs")
    }

    pub async fn session_of_new_user(&self, username: &str, role: UserRole) -> String {
        let password = format!("{username}-password");
        self.state
            .create_user_use_case
            .execute(username, &password, role)
            .await
            .expect("create test user");
        let issued = self
            .state
            .login_use_case
            .execute(username, &password)
            .await
            .expect("log test user in");
        issued.token.as_str().to_string()
    }

    pub async fn get_text_as(&self, uri: &str, session: &str) -> (axum::http::StatusCode, String) {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let request = Request::builder()
            .uri(uri)
            .header(COOKIE, session_cookie(session))
            .body(Body::empty())
            .unwrap();
        let response = self
            .anonymous_router
            .clone()
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    pub async fn get_text(&self, uri: &str) -> (axum::http::StatusCode, String) {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let response = self
            .router
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }
}

pub fn minimal_epub(title: &str, author: &str, chapter_xhtml: &str) -> Vec<u8> {
    epub_with_chapters(title, author, &[chapter_xhtml])
}

pub fn epub_with_chapters(title: &str, author: &str, chapters: &[&str]) -> Vec<u8> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("mimetype", stored).unwrap();
    writer.write_all(b"application/epub+zip").unwrap();
    writer
        .start_file("META-INF/container.xml", deflated)
        .unwrap();
    writer
        .write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#)
        .unwrap();
    let manifest: String = (1..=chapters.len())
        .map(|n| {
            format!(r#"<item id="ch{n}" href="ch{n}.xhtml" media-type="application/xhtml+xml"/>"#)
        })
        .collect();
    let spine: String = (1..=chapters.len())
        .map(|n| format!(r#"<itemref idref="ch{n}"/>"#))
        .collect();
    writer.start_file("OEBPS/content.opf", deflated).unwrap();
    writer
        .write_all(format!(r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator><dc:identifier id="id">fixture</dc:identifier><dc:language>en</dc:language></metadata><manifest>{manifest}</manifest><spine>{spine}</spine></package>"#).as_bytes())
        .unwrap();
    for (index, chapter) in chapters.iter().enumerate() {
        writer
            .start_file(format!("OEBPS/ch{}.xhtml", index + 1), deflated)
            .unwrap();
        writer.write_all(chapter.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

pub async fn upload_epub(app: &TestApp, epub: Vec<u8>) -> uuid::Uuid {
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let boundary = "fixture-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"fixture.epub\"\r\nContent-Type: application/epub+zip\r\n\r\n").as_bytes());
    body.extend_from_slice(&epub);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/books/upload")
                .header(
                    "Content-Type",
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header("Accept", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::CREATED);
    let json: serde_json::Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    uuid::Uuid::parse_str(json["file_ids"][0].as_str().unwrap()).unwrap()
}

pub async fn store_book_file(app: &TestApp, file: &domain::BookFile) {
    sqlx::query("INSERT INTO book_files (id, book_id, format, file_path, size_bytes) VALUES (?, ?, ?, ?, ?)")
        .bind(file.id.to_string())
        .bind(file.book_id.to_string())
        .bind(file.format.extension())
        .bind(&file.file_path)
        .bind(i64::try_from(file.size_bytes).unwrap())
        .execute(&app.pool)
        .await
        .unwrap();
}

pub struct Client<'a> {
    pub app: &'a TestApp,
    pub session: String,
}

impl Client<'_> {
    pub async fn send(
        &self,
        method: &str,
        uri: &str,
        body: Option<serde_json::Value>,
    ) -> (axum::http::StatusCode, String) {
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header(COOKIE, session_cookie(&self.session));
        if body.is_some() {
            request = request.header(axum::http::header::CONTENT_TYPE, "application/json");
        }
        let request = request
            .body(body.map_or_else(Body::empty, |json| Body::from(json.to_string())))
            .unwrap();
        let response = self
            .app
            .anonymous_router
            .clone()
            .oneshot(request)
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }
}

pub async fn delivery_progress(
    router: &Router,
    delivery_id: &str,
) -> (axum::http::StatusCode, serde_json::Value) {
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/deliveries/{delivery_id}"))
                .header(axum::http::header::ACCEPT, "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

pub async fn finished_delivery(router: &Router, started: &serde_json::Value) -> serde_json::Value {
    let delivery_id = started["delivery_id"]
        .as_str()
        .unwrap_or_else(|| panic!("no delivery id in {started}"));
    for _ in 0..100 {
        let (status, progress) = delivery_progress(router, delivery_id).await;
        assert_eq!(status, axum::http::StatusCode::OK, "{progress}");
        if progress["state"] != "sending" {
            return progress;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("delivery {delivery_id} never finished");
}
