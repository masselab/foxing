use infrastructure::sqlite::{init_sqlite_pool, MIGRATOR};
use sqlx::migrate::Migrator;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::str::FromStr;

async fn database_migrated_before(url: &str, first_pending_version: i64) -> SqlitePool {
    let options = SqliteConnectOptions::from_str(url)
        .unwrap()
        .foreign_keys(true);
    let pool = SqlitePool::connect_with(options).await.unwrap();
    let earlier = Migrator {
        migrations: Cow::Owned(
            MIGRATOR
                .iter()
                .filter(|migration| migration.version < first_pending_version)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    earlier.run(&pool).await.unwrap();
    pool
}

#[tokio::test]
async fn device_address_migration_keeps_the_first_of_each_duplicate() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("legacy.db").display()
    );
    let legacy = database_migrated_before(&url, 20261012000001).await;
    for (id, email, created_at) in [
        ("first", "Reader@Kindle.com", "2026-01-01T00:00:00+00:00"),
        ("second", "reader@kindle.com", "2026-01-02T00:00:00+00:00"),
        ("third", "READER@KINDLE.COM", "2026-01-03T00:00:00+00:00"),
        ("other", "other@kobo.com", "2026-01-04T00:00:00+00:00"),
    ] {
        sqlx::query("INSERT INTO devices (id, name, email, kind, created_at) VALUES (?, 'Reader', ?, 'kindle', ?)")
            .bind(id)
            .bind(email)
            .bind(created_at)
            .execute(&legacy)
            .await
            .unwrap();
    }
    legacy.close().await;

    let pool = init_sqlite_pool(&url).await.unwrap();
    let kept: Vec<String> = sqlx::query_scalar("SELECT id FROM devices ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(kept, vec!["first".to_string(), "other".to_string()]);

    let duplicate = sqlx::query("INSERT INTO devices (id, name, email, kind, created_at) VALUES ('late', 'Reader', 'reader@KINDLE.com', 'kindle', '2026-02-01T00:00:00+00:00')")
        .execute(&pool)
        .await;
    assert!(
        duplicate.is_err(),
        "the address must stay unique after the migration"
    );
}
