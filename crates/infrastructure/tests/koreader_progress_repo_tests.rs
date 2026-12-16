use domain::{
    KoreaderDocument, KoreaderProgress, KoreaderProgressRepository, User, UserRepository, UserRole,
};
use infrastructure::sqlite::{
    init_sqlite_pool, SqliteKoreaderProgressRepository, SqliteUserRepository,
};

fn document(name: &str) -> KoreaderDocument {
    KoreaderDocument::parse(name).unwrap()
}

fn position(user: &User, name: &str, percentage: f64) -> KoreaderProgress {
    KoreaderProgress::new(
        user.id,
        document(name),
        format!("page {percentage}"),
        percentage,
        "Kobo".to_string(),
        None,
    )
    .unwrap()
}

#[tokio::test]
async fn the_document_cap_refuses_new_documents_but_keeps_updating_known_ones() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let progress = SqliteKoreaderProgressRepository::new(pool.clone());
    let users = SqliteUserRepository::new(pool.clone());
    let reader = User::new("cap_reader", "hash", UserRole::Member).unwrap();
    users.save(&reader).await.unwrap();

    assert!(progress
        .save_within_limit(&position(&reader, "first", 0.1), 1)
        .await
        .unwrap());
    assert!(!progress
        .save_within_limit(&position(&reader, "second", 0.2), 1)
        .await
        .unwrap());
    assert!(progress
        .save_within_limit(&position(&reader, "first", 0.9), 1)
        .await
        .unwrap());

    let kept = progress
        .find(reader.id, &document("first"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept.percentage, 0.9);
    assert!(progress
        .find(reader.id, &document("second"))
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn deleting_an_account_drops_its_positions() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let progress = SqliteKoreaderProgressRepository::new(pool.clone());
    let users = SqliteUserRepository::new(pool.clone());
    let reader = User::new("gone_reader", "hash", UserRole::Member).unwrap();
    users.save(&reader).await.unwrap();
    progress
        .save_within_limit(&position(&reader, "book", 0.5), 10)
        .await
        .unwrap();

    assert!(users.delete_keeping_an_admin(reader.id).await.unwrap());

    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM koreader_progress")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}
