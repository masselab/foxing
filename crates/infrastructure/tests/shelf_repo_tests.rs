use chrono::Utc;
use domain::{Shelf, ShelfOwner, ShelfRepository, User, UserRepository, UserRole};
use infrastructure::sqlite::{init_sqlite_pool, SqliteShelfRepository, SqliteUserRepository};
use uuid::Uuid;

#[tokio::test]
async fn books_join_a_shelf_in_order_and_a_deleted_account_takes_its_shelves() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let shelves = SqliteShelfRepository::new(pool.clone());
    let users = SqliteUserRepository::new(pool.clone());
    let admin = User::new("shelf_admin", "hash", UserRole::Admin).unwrap();
    let member = User::new("shelf_member", "hash", UserRole::Member).unwrap();
    users.save(&admin).await.unwrap();
    users.save(&member).await.unwrap();
    let mut book_ids = Vec::new();
    for title in ["First", "Second", "Third"] {
        let book_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO books (id, title, title_sort, author_sort, created_at) VALUES (?, ?, ?, '', '2026-01-01T00:00:00+00:00')",
        )
        .bind(book_id.to_string())
        .bind(title)
        .bind(title)
        .execute(&pool)
        .await
        .unwrap();
        book_ids.push(book_id);
    }
    let private = Shelf::new("Mine", ShelfOwner::Private(member.id)).unwrap();
    shelves.insert(&private).await.unwrap();
    for book_id in [book_ids[2], book_ids[0], book_ids[2], book_ids[1]] {
        shelves
            .add_book(private.id, book_id, Utc::now())
            .await
            .unwrap();
    }
    shelves.remove_book(private.id, book_ids[0]).await.unwrap();
    shelves
        .add_book(private.id, book_ids[0], Utc::now())
        .await
        .unwrap();

    let order: Vec<(String, i64)> = sqlx::query_as(
        "SELECT book_id, position FROM shelf_books WHERE shelf_id = ? ORDER BY position",
    )
    .bind(private.id.to_string())
    .fetch_all(&pool)
    .await
    .unwrap();
    let expected: Vec<(String, i64)> = [(book_ids[2], 0), (book_ids[1], 2), (book_ids[0], 3)]
        .into_iter()
        .map(|(id, position)| (id.to_string(), position))
        .collect();
    assert_eq!(order, expected);
    assert_eq!(
        shelves.list_visible_to(member.id).await.unwrap()[0].book_count,
        3
    );
    assert!(shelves.list_visible_to(admin.id).await.unwrap().is_empty());

    assert!(users.delete_keeping_an_admin(member.id).await.unwrap());
    assert!(shelves.get(private.id).await.unwrap().is_none());
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM shelf_books")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
    let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM books")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 3);
}
