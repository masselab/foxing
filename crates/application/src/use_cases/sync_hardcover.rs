use chrono::Utc;
use domain::{
    hardcover_status_id, reading_status_from_hardcover, DeviceAuthorization, DomainError,
    HardcoverAccount, HardcoverAccountRepository, HardcoverGateway, HardcoverSyncReport,
    HardcoverTokens, LibraryEntry, PendingStatus, StatusDelivery, User, HARDCOVER_PULL_PAGE,
    HARDCOVER_PULL_PAGES, HARDCOVER_SYNC_BATCH,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct SyncHardcoverUseCase {
    gateway: Arc<dyn HardcoverGateway>,
    accounts: Arc<dyn HardcoverAccountRepository>,
}

impl SyncHardcoverUseCase {
    pub fn new(
        gateway: Arc<dyn HardcoverGateway>,
        accounts: Arc<dyn HardcoverAccountRepository>,
    ) -> Self {
        Self { gateway, accounts }
    }

    pub async fn account(&self, user: &User) -> Result<Option<HardcoverAccount>, DomainError> {
        self.accounts.get(user.id).await
    }

    pub async fn begin_link(&self) -> Result<DeviceAuthorization, DomainError> {
        self.gateway.begin_device_authorization().await
    }

    pub async fn finish_link(
        &self,
        user_id: Uuid,
        authorization: &DeviceAuthorization,
    ) -> Result<HardcoverAccount, DomainError> {
        let tokens = self.gateway.await_device_tokens(authorization).await?;
        let profile = self.gateway.profile(&tokens.access_token).await?;
        let account = HardcoverAccount {
            user_id,
            profile,
            tokens,
            connected_at: Utc::now(),
            last_sync: None,
            pulled_through: None,
        };
        self.accounts.save(&account).await?;
        Ok(account)
    }

    pub async fn disconnect(&self, user: &User) -> Result<(), DomainError> {
        if let Some(account) = self.accounts.get(user.id).await? {
            if let Err(error) = self.gateway.revoke(&account.tokens).await {
                tracing::warn!("Hardcover token revocation failed: {error}");
            }
            self.accounts.delete(user.id).await?;
        }
        Ok(())
    }

    pub async fn sync_all(&self) -> Result<(), DomainError> {
        for user_id in self.accounts.linked_users().await? {
            if let Err(error) = self.sync_user(user_id).await {
                tracing::warn!("Hardcover sync for account {user_id} failed: {error}");
            }
        }
        Ok(())
    }

    pub async fn sync(&self, user: &User) -> Result<HardcoverSyncReport, DomainError> {
        self.sync_user(user.id).await
    }

    async fn sync_user(&self, user_id: Uuid) -> Result<HardcoverSyncReport, DomainError> {
        let account = self.accounts.get(user_id).await?.ok_or_else(|| {
            DomainError::NotFound("This account is not connected to Hardcover".to_string())
        })?;
        let tokens = self.fresh_tokens(&account).await?;
        let mut report = HardcoverSyncReport {
            at: Some(Utc::now()),
            ..HardcoverSyncReport::default()
        };
        if let Err(error) = self.pull(&account, &tokens, &mut report).await {
            tracing::warn!("Reading the Hardcover library failed: {error}");
            report.failed += 1;
        }
        for pending in self
            .accounts
            .pending_statuses(user_id, HARDCOVER_SYNC_BATCH)
            .await?
        {
            match self
                .deliver(&tokens.access_token, account.profile.id, &pending)
                .await
            {
                Ok(delivery) => {
                    match delivery {
                        StatusDelivery::Sent { .. } => report.sent += 1,
                        StatusDelivery::WithoutIsbn => report.without_isbn += 1,
                        StatusDelivery::NotFound => report.not_found += 1,
                    }
                    self.accounts
                        .record_delivery(user_id, &pending, &delivery)
                        .await?;
                }
                Err(error) => {
                    tracing::warn!("Hardcover rejected a status update: {error}");
                    report.failed += 1;
                    break;
                }
            }
        }
        self.accounts.record_sync(user_id, &report).await?;
        Ok(report)
    }

    async fn pull(
        &self,
        account: &HardcoverAccount,
        tokens: &HardcoverTokens,
        report: &mut HardcoverSyncReport,
    ) -> Result<(), DomainError> {
        let isbns = self.accounts.library_isbns().await?;
        if isbns.is_empty() {
            return Ok(());
        }
        let mut since = account.pulled_through;
        for _ in 0..HARDCOVER_PULL_PAGES {
            let entries = self
                .gateway
                .library_changes(
                    &tokens.access_token,
                    account.profile.id,
                    since,
                    &isbns,
                    HARDCOVER_PULL_PAGE,
                )
                .await?;
            for entry in &entries {
                report.received += self.receive(account.user_id, entry).await?;
            }
            let Some(last) = entries.last() else {
                break;
            };
            since = Some(last.updated_at);
            self.accounts
                .record_pull(account.user_id, last.updated_at)
                .await?;
            if entries.len() < HARDCOVER_PULL_PAGE {
                break;
            }
        }
        Ok(())
    }

    async fn receive(&self, user_id: Uuid, entry: &LibraryEntry) -> Result<u32, DomainError> {
        let Some(status) = reading_status_from_hardcover(entry.status_id) else {
            return Ok(0);
        };
        let mut changed = 0;
        for local in self.accounts.local_statuses(user_id, &entry.isbns).await? {
            if local
                .updated_at
                .is_some_and(|updated_at| updated_at >= entry.updated_at)
            {
                continue;
            }
            self.accounts
                .apply_remote_status(user_id, local.book_id, status, entry)
                .await?;
            if local.status != Some(status) {
                changed += 1;
            }
        }
        Ok(changed)
    }

    async fn fresh_tokens(
        &self,
        account: &HardcoverAccount,
    ) -> Result<HardcoverTokens, DomainError> {
        if !account.tokens.needs_refresh(Utc::now()) {
            return Ok(account.tokens.clone());
        }
        let tokens = self.gateway.refresh(&account.tokens).await?;
        self.accounts.save_tokens(account.user_id, &tokens).await?;
        Ok(tokens)
    }

    async fn deliver(
        &self,
        access_token: &str,
        hardcover_user_id: i64,
        pending: &PendingStatus,
    ) -> Result<StatusDelivery, DomainError> {
        let status_id = hardcover_status_id(pending.status);
        let edition = match (&pending.edition, &pending.isbn) {
            (Some(edition), _) => edition.clone(),
            (None, None) => return Ok(StatusDelivery::WithoutIsbn),
            (None, Some(isbn)) => match self.gateway.edition_by_isbn(access_token, isbn).await? {
                Some(edition) => edition,
                None => return Ok(StatusDelivery::NotFound),
            },
        };
        let existing = match pending.user_book_id {
            Some(id) => Some(id),
            None => {
                self.gateway
                    .library_entry(access_token, hardcover_user_id, edition.book_id)
                    .await?
            }
        };
        let updated = match existing {
            Some(id) => match self.gateway.set_status(access_token, id, status_id).await {
                Ok(()) => Some(id),
                Err(DomainError::NotFound(_)) => None,
                Err(error) => return Err(error),
            },
            None => None,
        };
        let user_book_id = match updated {
            Some(id) => id,
            None => {
                self.gateway
                    .add_to_library(access_token, &edition, status_id)
                    .await?
            }
        };
        Ok(StatusDelivery::Sent {
            edition,
            user_book_id,
        })
    }
}
