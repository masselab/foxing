use application::SyncHardcoverUseCase;
use async_trait::async_trait;
use chrono::{Duration, Utc};
use domain::{
    DeviceAuthorization, DomainError, HardcoverAccount, HardcoverAccountRepository,
    HardcoverEdition, HardcoverGateway, HardcoverProfile, HardcoverSyncReport, HardcoverTokens,
    PendingStatus, ReadingStatus, StatusDelivery, User, UserRole,
};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Default)]
struct Gateway {
    calls: Mutex<Vec<String>>,
    stale_entries: bool,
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
}

struct Accounts {
    account: Mutex<HardcoverAccount>,
    pending: Vec<PendingStatus>,
    delivered: Mutex<Vec<StatusDelivery>>,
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
}

fn setup(
    user: &User,
    expires_in: Duration,
    pending: Vec<PendingStatus>,
    gateway: Gateway,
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
        }),
        pending,
        delivered: Mutex::default(),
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
