use application::{
    AuthenticateUserUseCase, ClientNetwork, CreateUserUseCase, LoginAttemptPolicy, LoginThrottlePolicy,
};
use async_trait::async_trait;
use domain::{DomainError, PasswordHasher, PasswordVerification, User, UserRepository, UserRole};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const CLIENT: ClientNetwork = ClientNetwork::V4(Ipv4Addr::new(192, 0, 2, 1));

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

    async fn insert_if_no_users(&self, user: &User) -> Result<bool, DomainError> {
        let mut map = self.users.lock().unwrap();
        if !map.is_empty() {
            return Ok(false);
        }
        map.insert(user.id, user.clone());
        Ok(true)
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

fn per_username(policy: LoginAttemptPolicy) -> LoginThrottlePolicy {
    LoginThrottlePolicy {
        per_username: policy,
        ..LoginThrottlePolicy::STANDARD
    }
}

struct SimpleTestHasher;

#[async_trait::async_trait]
impl PasswordHasher for SimpleTestHasher {
    async fn hash_password(&self, password: &str) -> Result<String, DomainError> {
        Ok(format!("hash:{password}"))
    }

    async fn verify_password(
        &self,
        password: &str,
        stored_hash: &str,
    ) -> Result<PasswordVerification, DomainError> {
        if stored_hash == format!("hash:{password}") {
            Ok(PasswordVerification::Valid)
        } else if stored_hash == format!("legacy:{password}") {
            Ok(PasswordVerification::ValidNeedsRehash)
        } else {
            Ok(PasswordVerification::Invalid)
        }
    }

    async fn verify_against_decoy(&self, _password: &str) -> Result<(), DomainError> {
        Ok(())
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
        .execute("admin_user", "supersecret123", CLIENT)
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

    let wrong_pwd = auth_use_case.execute("alice", "wrongpass", CLIENT).await;
    assert!(wrong_pwd.is_err());

    let non_existent = auth_use_case.execute("bob", "mypassword1", CLIENT).await;
    assert!(non_existent.is_err());

    let empty_creds = auth_use_case.execute("", "", CLIENT).await;
    assert!(empty_creds.is_err());
}

#[tokio::test]
async fn test_legacy_hash_is_transparently_rehashed_on_successful_login() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);
    let legacy_user = User::new("legacy_reader", "legacy:OldSecret#1", UserRole::Member).unwrap();
    repo.save(&legacy_user).await.unwrap();

    let auth = AuthenticateUserUseCase::new(repo.clone(), hasher);
    let authenticated = auth.execute("legacy_reader", "OldSecret#1", CLIENT).await.unwrap();

    assert_eq!(authenticated.password_hash, "hash:OldSecret#1");
    let stored = repo.get_by_id(legacy_user.id).await.unwrap().unwrap();
    assert_eq!(stored.password_hash, "hash:OldSecret#1");
}

#[tokio::test]
async fn test_failed_login_never_rehashes_legacy_password() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);
    let legacy_user = User::new("legacy_reader", "legacy:OldSecret#1", UserRole::Member).unwrap();
    repo.save(&legacy_user).await.unwrap();

    let auth = AuthenticateUserUseCase::new(repo.clone(), hasher);
    assert!(auth.execute("legacy_reader", "wrong", CLIENT).await.is_err());

    let stored = repo.get_by_id(legacy_user.id).await.unwrap().unwrap();
    assert_eq!(stored.password_hash, "legacy:OldSecret#1");
}

#[tokio::test]
async fn test_first_admin_is_created_only_while_no_account_exists() {
    let repo = Arc::new(MockUserRepo::default());
    let create = CreateUserUseCase::new(repo.clone(), Arc::new(SimpleTestHasher));

    let first = create.execute_first_admin("founder", "founder-pass").await.unwrap();
    assert_eq!(first.map(|u| u.role), Some(UserRole::Admin));

    let second = create.execute_first_admin("intruder", "intruder-pass").await.unwrap();
    assert!(second.is_none());
    assert_eq!(repo.count().await.unwrap(), 1);
}

#[tokio::test]
async fn test_locked_account_rejects_even_the_correct_password_until_lockout_ends() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);
    CreateUserUseCase::new(repo.clone(), hasher.clone())
        .execute("alice", "mypassword1", UserRole::Member)
        .await
        .unwrap();
    let policy = LoginAttemptPolicy {
        max_failures: 2,
        ..LoginAttemptPolicy::STANDARD
    };
    let auth = AuthenticateUserUseCase::with_throttle_policy(repo, hasher, per_username(policy));

    for _ in 0..2 {
        assert!(matches!(
            auth.execute("alice", "wrong", CLIENT).await,
            Err(DomainError::AuthenticationError(_))
        ));
    }
    assert!(matches!(
        auth.execute("alice", "mypassword1", CLIENT).await,
        Err(DomainError::TooManyAttempts { .. })
    ));
}

#[tokio::test]
async fn test_unknown_usernames_are_throttled_like_real_ones() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);
    let policy = LoginAttemptPolicy {
        max_failures: 1,
        ..LoginAttemptPolicy::STANDARD
    };
    let auth = AuthenticateUserUseCase::with_throttle_policy(repo, hasher, per_username(policy));

    assert!(matches!(
        auth.execute("ghost", "whatever", CLIENT).await,
        Err(DomainError::AuthenticationError(_))
    ));
    assert!(matches!(
        auth.execute("ghost", "whatever", CLIENT).await,
        Err(DomainError::TooManyAttempts { .. })
    ));
}

#[tokio::test]
async fn test_successful_login_resets_the_failure_count() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);
    CreateUserUseCase::new(repo.clone(), hasher.clone())
        .execute("alice", "mypassword1", UserRole::Member)
        .await
        .unwrap();
    let policy = LoginAttemptPolicy {
        max_failures: 2,
        ..LoginAttemptPolicy::STANDARD
    };
    let auth = AuthenticateUserUseCase::with_throttle_policy(repo, hasher, per_username(policy));

    assert!(auth.execute("alice", "wrong", CLIENT).await.is_err());
    auth.execute("alice", "mypassword1", CLIENT).await.unwrap();
    assert!(auth.execute("alice", "wrong", CLIENT).await.is_err());
    auth.execute("alice", "mypassword1", CLIENT).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn test_a_burst_of_parallel_guesses_gets_no_more_than_the_allowed_attempts() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);
    CreateUserUseCase::new(repo.clone(), hasher.clone())
        .execute("alice", "mypassword1", UserRole::Member)
        .await
        .unwrap();
    let auth = Arc::new(AuthenticateUserUseCase::new(repo, hasher));

    let guesses = (0..50).map(|guess| {
        let auth = auth.clone();
        tokio::spawn(async move { auth.execute("alice", &format!("guess-{guess}"), CLIENT).await })
    });
    let outcomes = futures_util::future::join_all(guesses).await;
    let verified = outcomes
        .into_iter()
        .filter(|outcome| matches!(outcome, Ok(Err(DomainError::AuthenticationError(_)))))
        .count();
    assert_eq!(verified, LoginAttemptPolicy::STANDARD.max_failures as usize);
}

struct BusyThenReadyHasher {
    busy_calls_left: Mutex<u32>,
}

#[async_trait::async_trait]
impl PasswordHasher for BusyThenReadyHasher {
    async fn hash_password(&self, password: &str) -> Result<String, DomainError> {
        Ok(format!("hash:{password}"))
    }

    async fn verify_password(
        &self,
        password: &str,
        stored_hash: &str,
    ) -> Result<PasswordVerification, DomainError> {
        let mut busy_calls_left = self.busy_calls_left.lock().unwrap();
        if *busy_calls_left > 0 {
            *busy_calls_left -= 1;
            return Err(DomainError::ServiceBusy { retry_after_seconds: 5 });
        }
        if stored_hash == format!("hash:{password}") {
            Ok(PasswordVerification::Valid)
        } else {
            Ok(PasswordVerification::Invalid)
        }
    }

    async fn verify_against_decoy(&self, _password: &str) -> Result<(), DomainError> {
        Err(DomainError::ServiceBusy { retry_after_seconds: 5 })
    }
}

#[tokio::test]
async fn busy_password_checks_surface_as_busy_and_never_lock_the_account() {
    let repo = Arc::new(MockUserRepo::default());
    repo.save(&User::new("patient_reader", "hash:Patience#1", UserRole::Member).unwrap())
        .await
        .unwrap();
    let hasher = Arc::new(BusyThenReadyHasher {
        busy_calls_left: Mutex::new(LoginAttemptPolicy::STANDARD.max_failures * 2),
    });
    let auth = AuthenticateUserUseCase::new(repo, hasher);

    for _ in 0..LoginAttemptPolicy::STANDARD.max_failures * 2 {
        let outcome = auth.execute("patient_reader", "Patience#1", CLIENT).await;
        assert!(
            matches!(outcome, Err(DomainError::ServiceBusy { retry_after_seconds: 5 })),
            "{outcome:?}"
        );
    }
    let unknown = auth.execute("nobody_here", "whatever", CLIENT).await;
    assert!(matches!(unknown, Err(DomainError::ServiceBusy { .. })), "{unknown:?}");

    let user = auth.execute("patient_reader", "Patience#1", CLIENT).await.unwrap();
    assert_eq!(user.username, "patient_reader");
}

fn per_client(max_failures: u32) -> LoginThrottlePolicy {
    LoginThrottlePolicy {
        per_client: LoginAttemptPolicy {
            max_failures,
            ..LoginAttemptPolicy::PER_CLIENT
        },
        ..LoginThrottlePolicy::STANDARD
    }
}

#[tokio::test]
async fn one_client_guessing_across_usernames_is_locked_out_but_other_clients_are_not() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);
    CreateUserUseCase::new(repo.clone(), hasher.clone())
        .execute("alice", "mypassword1", UserRole::Member)
        .await
        .unwrap();
    let auth = AuthenticateUserUseCase::with_throttle_policy(repo, hasher, per_client(3));

    for guess in 0..3 {
        let outcome = auth.execute(&format!("victim-{guess}"), "guess", CLIENT).await;
        assert!(matches!(outcome, Err(DomainError::AuthenticationError(_))), "{outcome:?}");
    }
    let locked = auth.execute("alice", "mypassword1", CLIENT).await;
    assert!(matches!(locked, Err(DomainError::TooManyAttempts { .. })), "{locked:?}");
    let neighbour = ClientNetwork::V4(Ipv4Addr::new(192, 0, 2, 2));
    assert_eq!(auth.execute("alice", "mypassword1", neighbour).await.unwrap().username, "alice");
}

#[tokio::test]
async fn refusals_caused_by_a_locked_username_do_not_count_against_the_client() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);
    CreateUserUseCase::new(repo.clone(), hasher.clone())
        .execute("alice", "mypassword1", UserRole::Member)
        .await
        .unwrap();
    let policy = LoginThrottlePolicy {
        per_username: LoginAttemptPolicy {
            max_failures: 1,
            ..LoginAttemptPolicy::STANDARD
        },
        ..per_client(3)
    };
    let auth = AuthenticateUserUseCase::with_throttle_policy(repo, hasher, policy);

    assert!(matches!(
        auth.execute("ghost", "guess", CLIENT).await,
        Err(DomainError::AuthenticationError(_))
    ));
    for _ in 0..10 {
        assert!(matches!(
            auth.execute("ghost", "guess", CLIENT).await,
            Err(DomainError::TooManyAttempts { .. })
        ));
    }
    assert_eq!(auth.execute("alice", "mypassword1", CLIENT).await.unwrap().username, "alice");
}

#[tokio::test]
async fn busy_password_checks_never_count_against_the_client() {
    let repo = Arc::new(MockUserRepo::default());
    repo.save(&User::new("patient_reader", "hash:Patience#1", UserRole::Member).unwrap())
        .await
        .unwrap();
    let hasher = Arc::new(BusyThenReadyHasher {
        busy_calls_left: Mutex::new(0),
    });
    let auth = AuthenticateUserUseCase::with_throttle_policy(repo, hasher, per_client(3));

    for guess in 0..10 {
        let outcome = auth.execute(&format!("reader-{guess}"), "Patience#1", CLIENT).await;
        assert!(matches!(outcome, Err(DomainError::ServiceBusy { .. })), "{outcome:?}");
    }
    assert_eq!(auth.execute("patient_reader", "Patience#1", CLIENT).await.unwrap().username, "patient_reader");
}

#[tokio::test]
async fn a_success_from_the_client_does_not_clear_its_earlier_failures() {
    let repo = Arc::new(MockUserRepo::default());
    let hasher = Arc::new(SimpleTestHasher);
    CreateUserUseCase::new(repo.clone(), hasher.clone())
        .execute("alice", "mypassword1", UserRole::Member)
        .await
        .unwrap();
    let auth = AuthenticateUserUseCase::with_throttle_policy(repo, hasher, per_client(3));

    for guess in 0..2 {
        assert!(auth.execute(&format!("victim-{guess}"), "guess", CLIENT).await.is_err());
    }
    auth.execute("alice", "mypassword1", CLIENT).await.unwrap();
    assert!(matches!(
        auth.execute("victim-2", "guess", CLIENT).await,
        Err(DomainError::AuthenticationError(_))
    ));
    assert!(matches!(
        auth.execute("alice", "mypassword1", CLIENT).await,
        Err(DomainError::TooManyAttempts { .. })
    ));
}
