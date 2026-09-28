#![allow(dead_code)]

use application::PluginRegistry;
use axum::body::Body;
use axum::http::header::COOKIE;
use axum::http::{HeaderValue, Request};
use axum::middleware::map_request;
use axum::Router;
use domain::{AuthorRepository, UserRole};
use infrastructure::crypto::AppSecret;
use infrastructure::sqlite::init_sqlite_pool;
use infrastructure::sqlite::SqliteAuthorRepository;
use sqlx::SqlitePool;
use std::sync::Arc;
use tempfile::TempDir;
use web::bootstrap::{build_app_state, AppConfig, DeliveryBackend};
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

pub const TEST_ADMIN_USERNAME: &str = "test_admin";
pub const TEST_ADMIN_PASSWORD: &str = "test-admin-password";

#[derive(Default)]
pub struct TestAppBuilder {
    plugin_registry: Option<PluginRegistry>,
    file_database: bool,
    without_admin: bool,
    security: Option<SecurityConfig>,
}

impl TestAppBuilder {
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
            delivery: DeliveryBackend::LocalSpoolOnly,
            security: self.security.unwrap_or_default(),
            app_secret: AppSecret::from_passphrase("integration-test-secret-0123456789abcdef")
                .expect("valid test secret"),
        };
        let state = build_app_state(
            pool.clone(),
            &config,
            self.plugin_registry.unwrap_or_default(),
        );
        let anonymous_router = app_router(state.clone());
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
}
