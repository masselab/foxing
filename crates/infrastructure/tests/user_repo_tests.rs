use domain::{PasswordHasher, User, UserRepository, UserRole};
use infrastructure::auth::{hash_password, verify_password, Sha256PasswordHasher};
use infrastructure::sqlite::{init_sqlite_pool, SqliteUserRepository};
use uuid::Uuid;

#[test]
fn test_password_hasher_and_verifier() {
    let hasher = Sha256PasswordHasher::new();
    let hashed = hasher.hash_password("MySecurePass#2026");

    assert!(hashed.starts_with("sha256:"));
    assert!(hasher.verify_password("MySecurePass#2026", &hashed));
    assert!(!hasher.verify_password("WrongPassword", &hashed));
    assert!(!hasher.verify_password("mysecurepass#2026", &hashed));

    let direct_hash = hash_password("DirectPass");
    assert!(verify_password("DirectPass", &direct_hash));
    assert!(!verify_password("DirectPass", "invalid_format"));
}

#[tokio::test]
async fn test_sqlite_user_repository_crud() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let user_repo = SqliteUserRepository::new(pool);

    assert_eq!(user_repo.count().await.unwrap(), 0);

    let user = User::new(
        "admin",
        hash_password("adminpass123"),
        UserRole::Admin,
    )
    .unwrap();

    user_repo.save(&user).await.unwrap();
    assert_eq!(user_repo.count().await.unwrap(), 1);

    let fetched_by_id = user_repo.get_by_id(user.id).await.unwrap().expect("User should exist");
    assert_eq!(fetched_by_id.username, "admin");
    assert_eq!(fetched_by_id.role, UserRole::Admin);

    let fetched_by_username = user_repo.get_by_username("admin").await.unwrap().expect("User should exist");
    assert_eq!(fetched_by_username.id, user.id);

    let non_existent = user_repo.get_by_username("nobody").await.unwrap();
    assert!(non_existent.is_none());

    let non_existent_id = user_repo.get_by_id(Uuid::new_v4()).await.unwrap();
    assert!(non_existent_id.is_none());

    let user2 = User::new(
        "reader_bob",
        hash_password("bobpass123"),
        UserRole::Member,
    )
    .unwrap();
    user_repo.save(&user2).await.unwrap();

    let all_users = user_repo.list_all().await.unwrap();
    assert_eq!(all_users.len(), 2);
    assert_eq!(all_users[0].username, "admin");
    assert_eq!(all_users[1].username, "reader_bob");
}
