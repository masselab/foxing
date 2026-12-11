use chrono::{Duration, Utc};
use domain::{
    PasswordHasher, PasswordVerification, Session, SessionRepository, SessionTokenService, User,
    UserRepository, UserRole,
};
use infrastructure::auth::{Argon2PasswordHasher, RandomSessionTokenService};
use infrastructure::sqlite::{init_sqlite_pool, SqliteSessionRepository, SqliteUserRepository};
use sha2::{Digest, Sha256};
use uuid::Uuid;

fn legacy_sha256_hash(salt: &str, password: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(password.as_bytes());
    format!("sha256:{salt}:{:x}", hasher.finalize())
}

#[tokio::test]
async fn test_argon2id_hash_is_phc_encoded_and_verifies() {
    let hasher = Argon2PasswordHasher::new();
    let hashed = hasher.hash_password("MySecurePass#2026").await.unwrap();

    assert!(hashed.starts_with("$argon2id$"));
    assert_eq!(
        hasher
            .verify_password("MySecurePass#2026", &hashed)
            .await
            .unwrap(),
        PasswordVerification::Valid
    );
    assert_eq!(
        hasher
            .verify_password("WrongPassword", &hashed)
            .await
            .unwrap(),
        PasswordVerification::Invalid
    );
    assert_eq!(
        hasher
            .verify_password("mysecurepass#2026", &hashed)
            .await
            .unwrap(),
        PasswordVerification::Invalid
    );
    assert_eq!(
        hasher
            .verify_password("DirectPass", "invalid_format")
            .await
            .unwrap(),
        PasswordVerification::Invalid
    );
}

#[tokio::test]
async fn test_legacy_sha256_hash_verifies_and_requests_rehash() {
    let hasher = Argon2PasswordHasher::new();
    let legacy = legacy_sha256_hash("0123456789abcdef", "OldSecret#1");

    assert_eq!(
        hasher
            .verify_password("OldSecret#1", &legacy)
            .await
            .unwrap(),
        PasswordVerification::ValidNeedsRehash
    );
    assert_eq!(
        hasher
            .verify_password("OldSecret#2", &legacy)
            .await
            .unwrap(),
        PasswordVerification::Invalid
    );
}

#[test]
fn test_session_tokens_are_unique_and_digested() {
    let tokens = RandomSessionTokenService::new();
    let first = tokens.generate();
    let second = tokens.generate();

    assert_ne!(first, second);
    assert_eq!(first.as_str().len(), 64);
    assert_eq!(tokens.digest(&first), tokens.digest(&first));
    assert_ne!(tokens.digest(&first), first.as_str());
}

#[tokio::test]
async fn test_sqlite_session_repository_resolves_only_active_sessions() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let user_repo = SqliteUserRepository::new(pool.clone());
    let session_repo = SqliteSessionRepository::new(pool);
    let user = User::new("reader", "$argon2id$placeholder", UserRole::Member).unwrap();
    user_repo.save(&user).await.unwrap();

    let active = Session::new("active-hash", user.id, Duration::hours(1)).unwrap();
    session_repo.insert(&active).await.unwrap();

    let resolved = session_repo
        .find_active_user("active-hash", Utc::now())
        .await
        .unwrap();
    assert_eq!(resolved.map(|u| u.id), Some(user.id));

    let after_expiry = Utc::now() + Duration::hours(2);
    assert!(session_repo
        .find_active_user("active-hash", after_expiry)
        .await
        .unwrap()
        .is_none());
    assert!(session_repo
        .find_active_user("unknown-hash", Utc::now())
        .await
        .unwrap()
        .is_none());

    assert_eq!(session_repo.delete_expired(after_expiry).await.unwrap(), 1);
    assert!(session_repo
        .find_active_user("active-hash", Utc::now())
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn test_sqlite_user_repository_crud() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let user_repo = SqliteUserRepository::new(pool);

    assert_eq!(user_repo.count().await.unwrap(), 0);

    let user = User::new(
        "admin",
        Argon2PasswordHasher::new()
            .hash_password("adminpass123")
            .await
            .unwrap(),
        UserRole::Admin,
    )
    .unwrap();

    user_repo.save(&user).await.unwrap();
    assert_eq!(user_repo.count().await.unwrap(), 1);

    let fetched_by_id = user_repo
        .get_by_id(user.id)
        .await
        .unwrap()
        .expect("User should exist");
    assert_eq!(fetched_by_id.username, "admin");
    assert_eq!(fetched_by_id.role, UserRole::Admin);

    let fetched_by_username = user_repo
        .get_by_username("admin")
        .await
        .unwrap()
        .expect("User should exist");
    assert_eq!(fetched_by_username.id, user.id);

    let non_existent = user_repo.get_by_username("nobody").await.unwrap();
    assert!(non_existent.is_none());

    let non_existent_id = user_repo.get_by_id(Uuid::new_v4()).await.unwrap();
    assert!(non_existent_id.is_none());

    let user2 = User::new(
        "reader_bob",
        Argon2PasswordHasher::new()
            .hash_password("bobpass123")
            .await
            .unwrap(),
        UserRole::Member,
    )
    .unwrap();
    user_repo.save(&user2).await.unwrap();

    let all_users = user_repo.list_all().await.unwrap();
    assert_eq!(all_users.len(), 2);
    assert_eq!(all_users[0].username, "admin");
    assert_eq!(all_users[1].username, "reader_bob");
}

#[tokio::test]
async fn test_insert_if_no_users_admits_exactly_one_first_account() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let repo = SqliteUserRepository::new(pool);
    let first = User::new("founder", "$argon2id$placeholder", UserRole::Admin).unwrap();
    let second = User::new("latecomer", "$argon2id$placeholder", UserRole::Admin).unwrap();

    let (first_inserted, second_inserted) = tokio::join!(
        repo.insert_if_no_users(&first),
        repo.insert_if_no_users(&second)
    );

    assert_ne!(first_inserted.unwrap(), second_inserted.unwrap());
    assert_eq!(repo.count().await.unwrap(), 1);
}

#[tokio::test]
async fn argon2_work_is_handed_off_instead_of_running_on_the_async_worker() {
    use futures_util::FutureExt;
    let hasher = Argon2PasswordHasher::new();
    let stored = hasher.hash_password("Offloaded#1").await.unwrap();

    assert!(hasher.hash_password("Offloaded#1").now_or_never().is_none());
    assert!(hasher
        .verify_password("Offloaded#1", &stored)
        .now_or_never()
        .is_none());
    assert!(hasher
        .verify_against_decoy("Offloaded#1")
        .now_or_never()
        .is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn saturated_hashing_queue_answers_busy_within_its_timeout() {
    let queue_timeout = std::time::Duration::from_millis(100);
    let hasher = Argon2PasswordHasher::with_limits(1, queue_timeout);
    let stored = Argon2PasswordHasher::new()
        .hash_password("Queued#1")
        .await
        .unwrap();
    let flood: Vec<_> = (0..8)
        .map(|_| {
            let hasher = hasher.clone();
            tokio::spawn(async move { hasher.verify_against_decoy("flooding").await })
        })
        .collect();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;

    let started = std::time::Instant::now();
    let outcome = hasher.verify_password("Queued#1", &stored).await;
    let waited = started.elapsed();

    assert!(
        matches!(
            outcome,
            Err(domain::DomainError::ServiceBusy {
                retry_after_seconds: 1
            })
        ),
        "{outcome:?}"
    );
    let busy_answer_bound = queue_timeout * if cfg!(debug_assertions) { 20 } else { 5 };
    assert!(waited < busy_answer_bound, "{waited:?}");
    let mut busy_flood = 0;
    for task in flood {
        if matches!(
            task.await.unwrap(),
            Err(domain::DomainError::ServiceBusy { .. })
        ) {
            busy_flood += 1;
        }
    }
    assert!(busy_flood > 0);
}

#[tokio::test]
async fn test_sqlite_user_repository_never_removes_the_last_administrator() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let repo = SqliteUserRepository::new(pool);
    let admin = User::new("first_admin", "$argon2id$placeholder", UserRole::Admin).unwrap();
    let member = User::new("reader", "$argon2id$placeholder", UserRole::Member).unwrap();
    repo.save(&admin).await.unwrap();
    repo.save(&member).await.unwrap();

    assert!(!repo.delete_keeping_an_admin(admin.id).await.unwrap());
    assert!(!repo
        .update_role_keeping_an_admin(admin.id, UserRole::Member)
        .await
        .unwrap());

    assert!(repo
        .update_role_keeping_an_admin(member.id, UserRole::Admin)
        .await
        .unwrap());
    assert!(repo
        .update_role_keeping_an_admin(admin.id, UserRole::Member)
        .await
        .unwrap());
    assert!(!repo.delete_keeping_an_admin(member.id).await.unwrap());
    assert!(repo.delete_keeping_an_admin(admin.id).await.unwrap());

    assert_eq!(repo.count().await.unwrap(), 1);
    let remaining = repo.get_by_id(member.id).await.unwrap().unwrap();
    assert_eq!(remaining.role, UserRole::Admin);
    assert!(!repo.delete_keeping_an_admin(Uuid::new_v4()).await.unwrap());
}

#[tokio::test]
async fn test_sqlite_password_update_and_session_revocation_keep_the_named_session() {
    let pool = init_sqlite_pool("sqlite::memory:").await.unwrap();
    let user_repo = SqliteUserRepository::new(pool.clone());
    let session_repo = SqliteSessionRepository::new(pool);
    let user = User::new("reader", "$argon2id$old", UserRole::Member).unwrap();
    let other = User::new("neighbour", "$argon2id$other", UserRole::Member).unwrap();
    user_repo.save(&user).await.unwrap();
    user_repo.save(&other).await.unwrap();
    for (hash, owner) in [
        ("kept", user.id),
        ("dropped", user.id),
        ("theirs", other.id),
    ] {
        let session = Session::new(hash, owner, Duration::hours(1)).unwrap();
        session_repo.insert(&session).await.unwrap();
    }

    assert!(user_repo
        .update_password_hash(user.id, "$argon2id$new")
        .await
        .unwrap());
    let updated = user_repo.get_by_id(user.id).await.unwrap().unwrap();
    assert_eq!(updated.password_hash, "$argon2id$new");
    assert_eq!(updated.role, UserRole::Member);

    assert_eq!(
        session_repo
            .delete_for_user(user.id, Some("kept"))
            .await
            .unwrap(),
        1
    );
    let alive = |hash: &'static str| {
        let session_repo = session_repo.clone();
        async move {
            session_repo
                .find_active_user(hash, Utc::now())
                .await
                .unwrap()
                .is_some()
        }
    };
    assert!(alive("kept").await);
    assert!(!alive("dropped").await);
    assert!(alive("theirs").await);

    assert_eq!(
        session_repo.delete_for_user(user.id, None).await.unwrap(),
        1
    );
    assert!(!alive("kept").await);
    assert!(alive("theirs").await);
}
