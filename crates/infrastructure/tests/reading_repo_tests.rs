use chrono::Utc;
use domain::{
    Bookmark, ChapterLocator, ReadingProgress, ReadingRepository, User, UserRepository, UserRole,
};
use infrastructure::sqlite::{init_sqlite_pool, SqliteReadingRepository, SqliteUserRepository};
use sqlx::SqlitePool;
use uuid::Uuid;

async fn book_file(pool: &SqlitePool) -> Uuid {
    let book_id = Uuid::new_v4();
    let file_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO books (id, title, title_sort, author_sort, created_at) VALUES (?, 'Book', 'Book', '', '2026-01-01T00:00:00+00:00')",
    )
    .bind(book_id.to_string())
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO book_files (id, book_id, format, file_path, size_bytes) VALUES (?, ?, 'epub', ?, 1)",
    )
    .bind(file_id.to_string())
    .bind(book_id.to_string())
    .bind(format!("{file_id}.epub"))
    .execute(pool)
    .await
    .unwrap();
    file_id
}

async fn reader(pool: &SqlitePool, name: &str) -> User {
    let user = User::new(name, "hash", UserRole::Member).unwrap();
    SqliteUserRepository::new(pool.clone())
        .save(&user)
        .await
        .unwrap();
    user
}

fn place(chapter: u32, progress: f64) -> ChapterLocator {
    ChapterLocator::new(chapter, progress).unwrap()
}

#[tokio::test]
async fn a_saved_place_replaces_the_previous_one_and_may_hold_only_a_percentage() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let reading = SqliteReadingRepository::new(pool.clone());
    let file_id = book_file(&pool).await;
    let user = reader(&pool, "progress_reader").await;
    assert_eq!(reading.progress(user.id, file_id).await.unwrap(), None);

    let mut progress = ReadingProgress {
        user_id: user.id,
        file_id,
        percentage: 0.25,
        locator: Some(place(1, 0.5)),
        updated_at: Utc::now(),
    };
    reading.save_progress(&progress).await.unwrap();
    assert_eq!(
        reading
            .progress(user.id, file_id)
            .await
            .unwrap()
            .unwrap()
            .locator,
        Some(place(1, 0.5))
    );

    progress.locator = None;
    progress.percentage = 0.8;
    reading.save_progress(&progress).await.unwrap();
    let saved = reading.progress(user.id, file_id).await.unwrap().unwrap();
    assert_eq!((saved.locator, saved.percentage), (None, 0.8));
}

#[tokio::test]
async fn bookmarks_stop_at_the_limit_and_go_with_their_account_or_file() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let reading = SqliteReadingRepository::new(pool.clone());
    let file_id = book_file(&pool).await;
    let user = reader(&pool, "bookmark_reader").await;
    let other = reader(&pool, "bookmark_other").await;

    for chapter in [2, 0] {
        let bookmark = Bookmark::new(user.id, file_id, place(chapter, 0.1), "mark").unwrap();
        assert!(reading.add_bookmark(&bookmark, 2).await.unwrap());
    }
    let refused = Bookmark::new(user.id, file_id, place(1, 0.0), "one too many").unwrap();
    assert!(!reading.add_bookmark(&refused, 2).await.unwrap());
    let listed = reading.bookmarks(user.id, file_id).await.unwrap();
    let chapters: Vec<u32> = listed.iter().map(|mark| mark.locator.chapter).collect();
    assert_eq!(chapters, [0, 2]);
    assert!(!reading
        .delete_bookmark(other.id, listed[0].id)
        .await
        .unwrap());
    assert!(reading
        .delete_bookmark(user.id, listed[0].id)
        .await
        .unwrap());

    let other_mark = Bookmark::new(other.id, file_id, place(0, 0.0), "theirs").unwrap();
    assert!(reading.add_bookmark(&other_mark, 2).await.unwrap());
    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(user.id.to_string())
        .execute(&pool)
        .await
        .unwrap();
    assert!(reading
        .bookmarks(user.id, file_id)
        .await
        .unwrap()
        .is_empty());
    sqlx::query("DELETE FROM book_files WHERE id = ?")
        .bind(file_id.to_string())
        .execute(&pool)
        .await
        .unwrap();
    assert!(reading
        .bookmarks(other.id, file_id)
        .await
        .unwrap()
        .is_empty());
}
