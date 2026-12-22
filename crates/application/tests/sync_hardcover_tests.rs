use application::SyncHardcoverUseCase;
use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use domain::{
    DeviceAuthorization, DomainError, HardcoverAccount, HardcoverAccountRepository,
    HardcoverEdition, HardcoverGateway, HardcoverProfile, HardcoverSyncReport, HardcoverTokens,
    LibraryEntry, LocalStatus, PendingStatus, ReadingStatus, StatusDelivery, User, UserRole,
};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Default)]
struct Gateway {
    calls: Mutex<Vec<String>>,
    stale_entries: bool,
    library: Vec<LibraryEntry>,
}

impl Gateway {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

fn tokens(name: &str, expires_in: Duration) -> HardcoverTokens {
    HardcoverTokens {
        access_token: format!("access-{name}"),
        refresh_token: Some(format!("refresh-{name}")),
        expires_at: Some(Utc::now() + expires_in),
    }
}

#[async_trait]
impl HardcoverGateway for Gateway {
    async fn begin_device_authorization(&self) -> Result<DeviceAuthorization, DomainError> {
        unreachable!()
    }
    async fn await_device_tokens(
        &self,
        _: &DeviceAuthorization,
    ) -> Result<HardcoverTokens, DomainError> {
        unreachable!()
    }
    async fn refresh(&self, old: &HardcoverTokens) -> Result<HardcoverTokens, DomainError> {
        self.record(format!("refresh {}", old.refresh_token.clone().unwrap()));
        Ok(tokens("renewed", Duration::days(7)))
    }
    async fn revoke(&self, _: &HardcoverTokens) -> Result<(), DomainError> {
        Ok(())
    }
    async fn profile(&self, _: &str) -> Result<HardcoverProfile, DomainError> {
        unreachable!()
    }
    async fn edition_by_isbn(
        &self,
        token: &str,
        isbn: &str,
    ) -> Result<Option<HardcoverEdition>, DomainError> {
        self.record(format!("edition {isbn} with {token}"));
        Ok(Some(HardcoverEdition {
            book_id: 70,
            edition_id: 7,
        }))
    }
    async fn library_entry(&self, _: &str, _: i64, _: i64) -> Result<Option<i64>, DomainError> {
        Ok(None)
    }
    async fn add_to_library(
        &self,
        _: &str,
        edition: &HardcoverEdition,
        status_id: i64,
    ) -> Result<i64, DomainError> {
        self.record(format!("add {} as {status_id}", edition.book_id));
        Ok(901)
    }
    async fn set_status(&self, _: &str, id: i64, status_id: i64) -> Result<(), DomainError> {
        self.record(format!("set {id} to {status_id}"));
        if self.stale_entries {
            Err(DomainError::NotFound("gone".to_string()))
        } else {
            Ok(())
        }
    }
    async fn library_changes(
        &self,
        _: &str,
        user_id: i64,
        since: Option<DateTime<Utc>>,
        isbns: &[String],
        limit: usize,
    ) -> Result<Vec<LibraryEntry>, DomainError> {
        self.record(format!(
            "library of {user_id} since {since:?} for {}",
            isbns.join(",")
        ));
        Ok(self
            .library
            .iter()
            .filter(|entry| since.is_none_or(|since| entry.updated_at > since))
            .take(limit)
            .cloned()
            .collect())
    }
}

#[derive(Default)]
struct Library {
    isbns: Vec<String>,
    locals: Vec<LocalStatus>,
    applied: Mutex<Vec<(Uuid, ReadingStatus)>>,
}

struct Accounts {
    account: Mutex<HardcoverAccount>,
    pending: Vec<PendingStatus>,
    delivered: Mutex<Vec<StatusDelivery>>,
    library: Library,
}

#[async_trait]
impl HardcoverAccountRepository for Accounts {
    async fn get(&self, _: Uuid) -> Result<Option<HardcoverAccount>, DomainError> {
        Ok(Some(self.account.lock().unwrap().clone()))
    }
    async fn linked_users(&self) -> Result<Vec<Uuid>, DomainError> {
        Ok(vec![self.account.lock().unwrap().user_id])
    }
    async fn save(&self, _: &HardcoverAccount) -> Result<(), DomainError> {
        Ok(())
    }
    async fn save_tokens(&self, _: Uuid, tokens: &HardcoverTokens) -> Result<(), DomainError> {
        self.account.lock().unwrap().tokens = tokens.clone();
        Ok(())
    }
    async fn delete(&self, _: Uuid) -> Result<bool, DomainError> {
        Ok(true)
    }
    async fn pending_statuses(&self, _: Uuid, _: usize) -> Result<Vec<PendingStatus>, DomainError> {
        Ok(self.pending.clone())
    }
    async fn record_delivery(
        &self,
        _: Uuid,
        _: &PendingStatus,
        delivery: &StatusDelivery,
    ) -> Result<(), DomainError> {
        self.delivered.lock().unwrap().push(delivery.clone());
        Ok(())
    }
    async fn record_sync(&self, _: Uuid, _: &HardcoverSyncReport) -> Result<(), DomainError> {
        Ok(())
    }
    async fn library_isbns(&self) -> Result<Vec<String>, DomainError> {
        Ok(self.library.isbns.clone())
    }
    async fn local_statuses(
        &self,
        _: Uuid,
        isbns: &[String],
    ) -> Result<Vec<LocalStatus>, DomainError> {
        assert_eq!(isbns, ["9780441013593".to_string()]);
        Ok(self.library.locals.clone())
    }
    async fn apply_remote_status(
        &self,
        _: Uuid,
        book_id: Uuid,
        status: ReadingStatus,
        _: &LibraryEntry,
    ) -> Result<(), DomainError> {
        self.library.applied.lock().unwrap().push((book_id, status));
        Ok(())
    }
    async fn record_pull(&self, _: Uuid, through: DateTime<Utc>) -> Result<(), DomainError> {
        self.account.lock().unwrap().pulled_through = Some(through);
        Ok(())
    }
}

fn setup(
    user: &User,
    expires_in: Duration,
    pending: Vec<PendingStatus>,
    gateway: Gateway,
) -> (SyncHardcoverUseCase, Arc<Gateway>, Arc<Accounts>) {
    setup_with_library(user, expires_in, pending, gateway, Library::default())
}

fn setup_with_library(
    user: &User,
    expires_in: Duration,
    pending: Vec<PendingStatus>,
    gateway: Gateway,
    library: Library,
) -> (SyncHardcoverUseCase, Arc<Gateway>, Arc<Accounts>) {
    let gateway = Arc::new(gateway);
    let accounts = Arc::new(Accounts {
        account: Mutex::new(HardcoverAccount {
            user_id: user.id,
            profile: HardcoverProfile {
                id: 42,
                username: "reader".to_string(),
            },
            tokens: tokens("first", expires_in),
            connected_at: Utc::now(),
            last_sync: None,
            pulled_through: None,
        }),
        pending,
        delivered: Mutex::default(),
        library,
    });
    (
        SyncHardcoverUseCase::new(gateway.clone(), accounts.clone()),
        gateway,
        accounts,
    )
}

fn pending(isbn: Option<&str>, user_book_id: Option<i64>) -> PendingStatus {
    PendingStatus {
        book_id: Uuid::new_v4(),
        status: ReadingStatus::Read,
        updated_at: Utc::now(),
        isbn: isbn.map(str::to_string),
        edition: user_book_id.map(|_| HardcoverEdition {
            book_id: 70,
            edition_id: 7,
        }),
        user_book_id,
    }
}

#[tokio::test]
async fn a_sign_in_close_to_expiry_is_renewed_before_sending() {
    let user = User::new("reader", "hash", UserRole::Member).unwrap();
    let (sync, gateway, accounts) = setup(
        &user,
        Duration::hours(2),
        vec![pending(Some("9780441013593"), None)],
        Gateway::default(),
    );
    let report = sync.sync(&user).await.unwrap();
    assert_eq!(report.sent, 1);
    assert_eq!(
        gateway.calls(),
        vec![
            "refresh refresh-first",
            "edition 9780441013593 with access-renewed",
            "add 70 as 3"
        ]
    );
    assert_eq!(
        accounts.account.lock().unwrap().tokens.access_token,
        "access-renewed"
    );
}

#[tokio::test]
async fn a_fresh_sign_in_is_used_as_it_is() {
    let user = User::new("reader", "hash", UserRole::Member).unwrap();
    let (sync, gateway, _) = setup(
        &user,
        Duration::days(6),
        vec![pending(None, None)],
        Gateway::default(),
    );
    let report = sync.sync(&user).await.unwrap();
    assert_eq!(report.without_isbn, 1);
    assert!(gateway.calls().is_empty());
}

#[tokio::test]
async fn an_entry_removed_on_hardcover_is_added_again() {
    let user = User::new("reader", "hash", UserRole::Member).unwrap();
    let (sync, gateway, accounts) = setup(
        &user,
        Duration::days(6),
        vec![pending(Some("9780441013593"), Some(900))],
        Gateway {
            stale_entries: true,
            ..Gateway::default()
        },
    );
    sync.sync(&user).await.unwrap();
    assert_eq!(gateway.calls(), vec!["set 900 to 3", "add 70 as 3"]);
    assert_eq!(
        accounts.delivered.lock().unwrap()[0],
        StatusDelivery::Sent {
            edition: HardcoverEdition {
                book_id: 70,
                edition_id: 7
            },
            user_book_id: 901
        }
    );
}

fn remote(status_id: i64, updated_at: DateTime<Utc>) -> LibraryEntry {
    LibraryEntry {
        user_book_id: 900,
        book_id: 70,
        edition_id: Some(7),
        status_id,
        updated_at,
        isbns: vec!["9780441013593".to_string()],
    }
}

fn local(status: Option<ReadingStatus>, updated_at: Option<DateTime<Utc>>) -> LocalStatus {
    LocalStatus {
        book_id: Uuid::new_v4(),
        status,
        updated_at,
    }
}

#[tokio::test]
async fn a_status_changed_on_hardcover_reaches_the_books_where_it_is_newer() {
    let user = User::new("reader", "hash", UserRole::Member).unwrap();
    let changed_on_hardcover = Utc::now() - Duration::minutes(10);
    let unmarked = local(None, None);
    let older = local(
        Some(ReadingStatus::WantToRead),
        Some(changed_on_hardcover - Duration::hours(1)),
    );
    let same = local(
        Some(ReadingStatus::Read),
        Some(changed_on_hardcover - Duration::hours(1)),
    );
    let newer = local(Some(ReadingStatus::Abandoned), Some(Utc::now()));
    let (sync, gateway, accounts) = setup_with_library(
        &user,
        Duration::days(6),
        Vec::new(),
        Gateway {
            library: vec![remote(3, changed_on_hardcover)],
            ..Gateway::default()
        },
        Library {
            isbns: vec!["9780441013593".to_string()],
            locals: vec![unmarked.clone(), older.clone(), same.clone(), newer],
            ..Library::default()
        },
    );
    let report = sync.sync(&user).await.unwrap();
    assert_eq!(report.received, 2);
    assert_eq!(
        *accounts.library.applied.lock().unwrap(),
        vec![
            (unmarked.book_id, ReadingStatus::Read),
            (older.book_id, ReadingStatus::Read),
            (same.book_id, ReadingStatus::Read),
        ]
    );
    assert_eq!(
        accounts.account.lock().unwrap().pulled_through,
        Some(changed_on_hardcover)
    );
    sync.sync(&user).await.unwrap();
    let calls = gateway.calls();
    assert_eq!(
        calls,
        vec![
            "library of 42 since None for 9780441013593".to_string(),
            format!(
                "library of 42 since {:?} for 9780441013593",
                Some(changed_on_hardcover)
            ),
        ]
    );
}

#[tokio::test]
async fn paused_and_ignored_books_on_hardcover_change_nothing() {
    let user = User::new("reader", "hash", UserRole::Member).unwrap();
    let at = Utc::now() - Duration::minutes(10);
    let (sync, _, accounts) = setup_with_library(
        &user,
        Duration::days(6),
        Vec::new(),
        Gateway {
            library: vec![remote(4, at), remote(6, at + Duration::seconds(1))],
            ..Gateway::default()
        },
        Library {
            isbns: vec!["9780441013593".to_string()],
            locals: vec![local(None, None)],
            ..Library::default()
        },
    );
    let report = sync.sync(&user).await.unwrap();
    assert_eq!(report.received, 0);
    assert!(accounts.library.applied.lock().unwrap().is_empty());
    assert_eq!(
        accounts.account.lock().unwrap().pulled_through,
        Some(at + Duration::seconds(1))
    );
}

#[tokio::test]
async fn a_library_without_isbns_asks_hardcover_nothing() {
    let user = User::new("reader", "hash", UserRole::Member).unwrap();
    let (sync, gateway, _) = setup(
        &user,
        Duration::days(6),
        Vec::new(),
        Gateway {
            library: vec![remote(3, Utc::now())],
            ..Gateway::default()
        },
    );
    let report = sync.sync(&user).await.unwrap();
    assert_eq!(report.received, 0);
    assert!(gateway.calls().is_empty());
}
