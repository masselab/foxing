#![allow(dead_code)]

use application::PluginRegistry;
use axum::Router;
use domain::AuthorRepository;
use infrastructure::sqlite::SqliteAuthorRepository;
use sqlx::SqlitePool;
use std::sync::Arc;
use infrastructure::sqlite::init_sqlite_pool;
use tempfile::TempDir;
use web::bootstrap::{build_app_state, AppConfig, DeliveryBackend};
use web::routes::app_router;
use web::state::AppState;

pub struct TestApp {
    pub router: Router,
    pub anonymous_router: Router,
    pub state: AppState,
    pub pool: SqlitePool,
    pub author_repo: Arc<dyn AuthorRepository>,
    pub dir: TempDir,
}

#[derive(Default)]
pub struct TestAppBuilder {
    plugin_registry: Option<PluginRegistry>,
    file_database: bool,
}

impl TestAppBuilder {
    pub fn plugin_registry(mut self, registry: PluginRegistry) -> Self {
        self.plugin_registry = Some(registry);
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
        };
        let state = build_app_state(
            pool.clone(),
            &config,
            self.plugin_registry.unwrap_or_default(),
        );
        let router = app_router(state.clone());
        TestApp {
            anonymous_router: router.clone(),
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
