use crate::errors::DomainError;
use crate::reading_status::ReadingStatus;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const HARDCOVER_SYNC_BATCH: usize = 20;
pub const HARDCOVER_PULL_PAGE: usize = 100;
pub const HARDCOVER_PULL_PAGES: usize = 5;

pub fn hardcover_status_id(status: ReadingStatus) -> i64 {
    match status {
        ReadingStatus::WantToRead => 1,
        ReadingStatus::Reading => 2,
        ReadingStatus::Read => 3,
        ReadingStatus::Abandoned => 5,
    }
}

pub fn reading_status_from_hardcover(status_id: i64) -> Option<ReadingStatus> {
    match status_id {
        1 => Some(ReadingStatus::WantToRead),
        2 => Some(ReadingStatus::Reading),
        3 => Some(ReadingStatus::Read),
        5 => Some(ReadingStatus::Abandoned),
        _ => None,
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct HardcoverTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
}

impl std::fmt::Debug for HardcoverTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HardcoverTokens")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl HardcoverTokens {
    pub fn needs_refresh(&self, now: DateTime<Utc>) -> bool {
        self.refresh_token.is_some()
            && self
                .expires_at
                .is_some_and(|expires_at| expires_at - chrono::Duration::days(1) <= now)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardcoverProfile {
    pub id: i64,
    pub username: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardcoverAccount {
    pub user_id: Uuid,
    pub profile: HardcoverProfile,
    pub tokens: HardcoverTokens,
    pub connected_at: DateTime<Utc>,
    pub last_sync: Option<HardcoverSyncReport>,
    pub pulled_through: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardcoverSyncReport {
    pub at: Option<DateTime<Utc>>,
    pub received: u32,
    pub sent: u32,
    pub without_isbn: u32,
    pub not_found: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceAuthorization {
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub handle: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardcoverEdition {
    pub book_id: i64,
    pub edition_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingStatus {
    pub book_id: Uuid,
    pub status: ReadingStatus,
    pub updated_at: DateTime<Utc>,
    pub isbn: Option<String>,
    pub edition: Option<HardcoverEdition>,
    pub user_book_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    pub user_book_id: i64,
    pub book_id: i64,
    pub edition_id: Option<i64>,
    pub status_id: i64,
    pub updated_at: DateTime<Utc>,
    pub isbns: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalStatus {
    pub book_id: Uuid,
    pub status: Option<ReadingStatus>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusDelivery {
    Sent {
        edition: HardcoverEdition,
        user_book_id: i64,
    },
    WithoutIsbn,
    NotFound,
}

#[async_trait]
pub trait HardcoverGateway: Send + Sync {
    async fn begin_device_authorization(&self) -> Result<DeviceAuthorization, DomainError>;
    async fn await_device_tokens(
        &self,
        authorization: &DeviceAuthorization,
    ) -> Result<HardcoverTokens, DomainError>;
    async fn refresh(&self, tokens: &HardcoverTokens) -> Result<HardcoverTokens, DomainError>;
    async fn revoke(&self, tokens: &HardcoverTokens) -> Result<(), DomainError>;
    async fn profile(&self, access_token: &str) -> Result<HardcoverProfile, DomainError>;
    async fn edition_by_isbn(
        &self,
        access_token: &str,
        isbn: &str,
    ) -> Result<Option<HardcoverEdition>, DomainError>;
    async fn library_entry(
        &self,
        access_token: &str,
        user_id: i64,
        book_id: i64,
    ) -> Result<Option<i64>, DomainError>;
    async fn add_to_library(
        &self,
        access_token: &str,
        edition: &HardcoverEdition,
        status_id: i64,
    ) -> Result<i64, DomainError>;
    async fn set_status(
        &self,
        access_token: &str,
        user_book_id: i64,
        status_id: i64,
    ) -> Result<(), DomainError>;
    async fn library_changes(
        &self,
        access_token: &str,
        user_id: i64,
        since: Option<DateTime<Utc>>,
        isbns: &[String],
        limit: usize,
    ) -> Result<Vec<LibraryEntry>, DomainError>;
}

#[async_trait]
pub trait HardcoverAccountRepository: Send + Sync {
    async fn get(&self, user_id: Uuid) -> Result<Option<HardcoverAccount>, DomainError>;
    async fn linked_users(&self) -> Result<Vec<Uuid>, DomainError>;
    async fn save(&self, account: &HardcoverAccount) -> Result<(), DomainError>;
    async fn save_tokens(&self, user_id: Uuid, tokens: &HardcoverTokens)
        -> Result<(), DomainError>;
    async fn delete(&self, user_id: Uuid) -> Result<bool, DomainError>;
    async fn pending_statuses(
        &self,
        user_id: Uuid,
        limit: usize,
    ) -> Result<Vec<PendingStatus>, DomainError>;
    async fn record_delivery(
        &self,
        user_id: Uuid,
        pending: &PendingStatus,
        delivery: &StatusDelivery,
    ) -> Result<(), DomainError>;
    async fn record_sync(
        &self,
        user_id: Uuid,
        report: &HardcoverSyncReport,
    ) -> Result<(), DomainError>;
    async fn library_isbns(&self) -> Result<Vec<String>, DomainError>;
    async fn local_statuses(
        &self,
        user_id: Uuid,
        isbns: &[String],
    ) -> Result<Vec<LocalStatus>, DomainError>;
    async fn apply_remote_status(
        &self,
        user_id: Uuid,
        book_id: Uuid,
        status: ReadingStatus,
        entry: &LibraryEntry,
    ) -> Result<(), DomainError>;
    async fn record_pull(&self, user_id: Uuid, through: DateTime<Utc>) -> Result<(), DomainError>;
}
