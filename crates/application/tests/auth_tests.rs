use application::{AuthenticateUserUseCase, CreateUserUseCase};
use async_trait::async_trait;
use domain::{DomainError, PasswordHasher, User, UserRepository, UserRole};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Default)]
struct MockUserRepo {
    users: Mutex<HashMap<Uuid, User>>,
}

#[async_trait]
impl UserRepository for MockUserRepo {
    async fn save(&self, user: &User) -> Result<(), DomainError> {
        let mut map = self.users.lock().unwrap();
        map.insert(user.id, user.clone());
        Ok(())
    }

    async fn get_by_id(&self, id: Uuid) -> Result<Option<User>, DomainError> {
        let map = self.users.lock().unwrap();
        Ok(map.get(&id).cloned())
    }

    async fn get_by_username(&self, username: &str) -> Result<Option<User>, DomainError> {
        let map = self.users.lock().unwrap();
        Ok(map.values().find(|u| u.username.eq_ignore_ascii_case(username)).cloned())
    }

    async fn list_all(&self) -> Result<Vec<User>, DomainError> {
        let map = self.users.lock().unwrap();
        let mut list: Vec<User> = map.values().cloned().collect();
        list.sort_by(|a, b| a.username.cmp(&b.username));
        Ok(list)
    }

    async fn count(&self) -> Result<usize, DomainError> {
        let map = self.users.lock().unwrap();
        Ok(map.len())
    }
}

struct SimpleTestHasher;

impl PasswordHasher for SimpleTestHasher {
    fn hash_password(&self, password: &str) -> String {
        format!("hash:{password}")
    }

    fn verify_password(&self, password: &str, stored_hash: &str) -> bool {
        stored_hash == format!("hash:{password}")
    }
}

#[tokio::test]
async fn test_create_user_and_authenticate_success() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);

    let create_use_case = CreateUserUseCase::new(repo.clone(), hasher.clone());
    let auth_use_case = AuthenticateUserUseCase::new(repo.clone(), hasher.clone());

    let user = create_use_case
        .execute("admin_user", "supersecret123", UserRole::Admin)
        .await
        .unwrap();

    assert_eq!(user.username, "admin_user");
    assert_eq!(user.role, UserRole::Admin);
    assert_eq!(user.password_hash, "hash:supersecret123");

    let auth_result = auth_use_case
        .execute("admin_user", "supersecret123")
        .await
        .unwrap();

    assert_eq!(auth_result.id, user.id);
    assert_eq!(auth_result.username, "admin_user");
}

#[tokio::test]
async fn test_create_user_validation_failures() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);

    let create_use_case = CreateUserUseCase::new(repo.clone(), hasher.clone());

    let short_pwd = create_use_case.execute("valid_user", "12345", UserRole::Member).await;
    assert!(short_pwd.is_err());

    let invalid_username = create_use_case.execute("ab", "secret123", UserRole::Member).await;
    assert!(invalid_username.is_err());

    let special_char_user = create_use_case.execute("user@invalid!", "secret123", UserRole::Member).await;
    assert!(special_char_user.is_err());

    create_use_case.execute("unique_user", "secret123", UserRole::Member).await.unwrap();
    let duplicate = create_use_case.execute("unique_user", "anothersecret", UserRole::Member).await;
    assert!(duplicate.is_err());
}

#[tokio::test]
async fn test_authenticate_user_failures() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);

    let create_use_case = CreateUserUseCase::new(repo.clone(), hasher.clone());
    let auth_use_case = AuthenticateUserUseCase::new(repo.clone(), hasher.clone());

    create_use_case.execute("alice", "mypassword1", UserRole::Member).await.unwrap();

    let wrong_pwd = auth_use_case.execute("alice", "wrongpass").await;
    assert!(wrong_pwd.is_err());

    let non_existent = auth_use_case.execute("bob", "mypassword1").await;
    assert!(non_existent.is_err());

    let empty_creds = auth_use_case.execute("", "").await;
    assert!(empty_creds.is_err());
}
