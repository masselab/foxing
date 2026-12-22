use super::{parse_uuid, repository_error, timestamp};
use crate::crypto::SecretCipher;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    DomainError, HardcoverAccount, HardcoverAccountRepository, HardcoverEdition, HardcoverProfile,
    HardcoverSyncReport, HardcoverTokens, LibraryEntry, LocalStatus, PendingStatus, ReadingStatus,
    StatusDelivery, ISBN_SCHEME,
};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteHardcoverAccountRepository {
    pool: SqlitePool,
    cipher: SecretCipher,
}

impl SqliteHardcoverAccountRepository {
    pub fn new(pool: SqlitePool, cipher: SecretCipher) -> Self {
        Self { pool, cipher }
    }

    fn sealed(&self, tokens: &HardcoverTokens) -> Result<(String, Option<String>), DomainError> {
        Ok((
            self.cipher.encrypt(&tokens.access_token)?,
            tokens
                .refresh_token
                .as_deref()
                .map(|token| self.cipher.encrypt(token))
                .transpose()?,
        ))
    }

    fn account_from(&self, row: &SqliteRow) -> Result<HardcoverAccount, DomainError> {
        let refresh: Option<String> = row.try_get("refresh_token").map_err(repository_error)?;
        let count = |column: &str| -> Result<u32, DomainError> {
            let value: i64 = row.try_get(column).map_err(repository_error)?;
            Ok(u32::try_from(value).unwrap_or(0))
        };
        let last_sync = match optional_timestamp(row, "last_sync_at")? {
            Some(at) => Some(HardcoverSyncReport {
                at: Some(at),
                received: count("last_received")?,
                sent: count("last_sent")?,
                without_isbn: count("last_without_isbn")?,
                not_found: count("last_not_found")?,
                failed: count("last_failed")?,
            }),
            None => None,
        };
        Ok(HardcoverAccount {
            user_id: parse_uuid(row.try_get("user_id").map_err(repository_error)?)?,
            profile: HardcoverProfile {
                id: row.try_get("hardcover_user_id").map_err(repository_error)?,
                username: row.try_get("username").map_err(repository_error)?,
            },
            tokens: HardcoverTokens {
                access_token: self
                    .cipher
                    .decrypt(row.try_get("access_token").map_err(repository_error)?)?,
                refresh_token: refresh
                    .as_deref()
                    .map(|token| self.cipher.decrypt(token))
                    .transpose()?,
                expires_at: optional_timestamp(row, "expires_at")?,
            },
            connected_at: timestamp(row, "connected_at")?,
            last_sync,
            pulled_through: optional_timestamp(row, "pulled_through")?,
        })
    }
}

fn optional_timestamp(row: &SqliteRow, column: &str) -> Result<Option<DateTime<Utc>>, DomainError> {
    let raw: Option<String> = row.try_get(column).map_err(repository_error)?;
    raw.map(|_| timestamp(row, column)).transpose()
}

fn optional_id(row: &SqliteRow, column: &str) -> Result<Option<i64>, DomainError> {
    row.try_get(column).map_err(repository_error)
}

#[async_trait]
impl HardcoverAccountRepository for SqliteHardcoverAccountRepository {
    async fn get(&self, user_id: Uuid) -> Result<Option<HardcoverAccount>, DomainError> {
        sqlx::query("SELECT * FROM hardcover_accounts WHERE user_id = ?")
            .bind(user_id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(repository_error)?
            .map(|row| self.account_from(&row))
            .transpose()
    }

    async fn linked_users(&self) -> Result<Vec<Uuid>, DomainError> {
        let ids: Vec<String> =
            sqlx::query_scalar("SELECT user_id FROM hardcover_accounts ORDER BY user_id")
                .fetch_all(&self.pool)
                .await
                .map_err(repository_error)?;
        ids.iter().map(|id| parse_uuid(id)).collect()
    }

    async fn save(&self, account: &HardcoverAccount) -> Result<(), DomainError> {
        let (access, refresh) = self.sealed(&account.tokens)?;
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        sqlx::query("DELETE FROM hardcover_accounts WHERE user_id = ?")
            .bind(account.user_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(repository_error)?;
        sqlx::query(
            "INSERT INTO hardcover_accounts (user_id, hardcover_user_id, username, access_token, refresh_token, expires_at, connected_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(account.user_id.to_string())
        .bind(account.profile.id)
        .bind(&account.profile.username)
        .bind(access)
        .bind(refresh)
        .bind(account.tokens.expires_at.map(|at| at.to_rfc3339()))
        .bind(account.connected_at.to_rfc3339())
        .execute(&mut *tx)
        .await
        .map_err(repository_error)?;
        tx.commit().await.map_err(repository_error)
    }

    async fn save_tokens(
        &self,
        user_id: Uuid,
        tokens: &HardcoverTokens,
    ) -> Result<(), DomainError> {
        let (access, refresh) = self.sealed(tokens)?;
        sqlx::query(
            "UPDATE hardcover_accounts SET access_token = ?, refresh_token = ?, expires_at = ? WHERE user_id = ?",
        )
        .bind(access)
        .bind(refresh)
        .bind(tokens.expires_at.map(|at| at.to_rfc3339()))
        .bind(user_id.to_string())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }

    async fn delete(&self, user_id: Uuid) -> Result<bool, DomainError> {
        let result = sqlx::query("DELETE FROM hardcover_accounts WHERE user_id = ?")
            .bind(user_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(result.rows_affected() > 0)
    }

    async fn pending_statuses(
        &self,
        user_id: Uuid,
        limit: usize,
    ) -> Result<Vec<PendingStatus>, DomainError> {
        let rows = sqlx::query(
            "SELECT rs.book_id, rs.status, rs.updated_at, bi.value AS isbn, \
             hb.hardcover_book_id, hb.edition_id, hb.user_book_id \
             FROM reading_status rs \
             LEFT JOIN book_identifiers bi ON bi.book_id = rs.book_id AND bi.scheme = ? \
             LEFT JOIN hardcover_books hb ON hb.user_id = rs.user_id AND hb.book_id = rs.book_id \
             WHERE rs.user_id = ? AND (hb.status_updated_at IS NULL OR hb.status_updated_at < rs.updated_at) \
             ORDER BY rs.updated_at, rs.book_id LIMIT ?",
        )
        .bind(ISBN_SCHEME)
        .bind(user_id.to_string())
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .fetch_all(&self.pool)
        .await
        .map_err(repository_error)?;
        rows.iter()
            .map(|row| {
                Ok(PendingStatus {
                    book_id: parse_uuid(row.try_get("book_id").map_err(repository_error)?)?,
                    status: ReadingStatus::from_code(
                        row.try_get("status").map_err(repository_error)?,
                    )?,
                    updated_at: timestamp(row, "updated_at")?,
                    isbn: row.try_get("isbn").map_err(repository_error)?,
                    edition: optional_id(row, "hardcover_book_id")?
                        .zip(optional_id(row, "edition_id")?)
                        .map(|(book_id, edition_id)| HardcoverEdition {
                            book_id,
                            edition_id,
                        }),
                    user_book_id: optional_id(row, "user_book_id")?,
                })
            })
            .collect()
    }

    async fn record_delivery(
        &self,
        user_id: Uuid,
        pending: &PendingStatus,
        delivery: &StatusDelivery,
    ) -> Result<(), DomainError> {
        let (outcome, edition, user_book_id) = match delivery {
            StatusDelivery::Sent {
                edition,
                user_book_id,
            } => ("sent", Some(edition), Some(*user_book_id)),
            StatusDelivery::WithoutIsbn => ("without_isbn", None, None),
            StatusDelivery::NotFound => ("not_found", None, None),
        };
        sqlx::query(
            "INSERT INTO hardcover_books (user_id, book_id, outcome, hardcover_book_id, edition_id, user_book_id, status_updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (user_id, book_id) DO UPDATE SET outcome = excluded.outcome, \
             hardcover_book_id = excluded.hardcover_book_id, edition_id = excluded.edition_id, \
             user_book_id = excluded.user_book_id, status_updated_at = excluded.status_updated_at",
        )
        .bind(user_id.to_string())
        .bind(pending.book_id.to_string())
        .bind(outcome)
        .bind(edition.map(|edition| edition.book_id))
        .bind(edition.map(|edition| edition.edition_id))
        .bind(user_book_id)
        .bind(pending.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }

    async fn record_sync(
        &self,
        user_id: Uuid,
        report: &HardcoverSyncReport,
    ) -> Result<(), DomainError> {
        sqlx::query(
            "UPDATE hardcover_accounts SET last_sync_at = ?, last_received = ?, last_sent = ?, last_without_isbn = ?, last_not_found = ?, last_failed = ? WHERE user_id = ?",
        )
        .bind(report.at.map(|at| at.to_rfc3339()))
        .bind(report.received)
        .bind(report.sent)
        .bind(report.without_isbn)
        .bind(report.not_found)
        .bind(report.failed)
        .bind(user_id.to_string())
        .execute(&self.pool)
        .await
        .map_err(repository_error)?;
        Ok(())
    }

    async fn library_isbns(&self) -> Result<Vec<String>, DomainError> {
        sqlx::query_scalar(
            "SELECT DISTINCT value FROM book_identifiers WHERE scheme = ? ORDER BY value",
        )
        .bind(ISBN_SCHEME)
        .fetch_all(&self.pool)
        .await
        .map_err(repository_error)
    }

    async fn local_statuses(
        &self,
        user_id: Uuid,
        isbns: &[String],
    ) -> Result<Vec<LocalStatus>, DomainError> {
        if isbns.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = sqlx::QueryBuilder::new(
            "SELECT DISTINCT bi.book_id, rs.status, rs.updated_at FROM book_identifiers bi \
             LEFT JOIN reading_status rs ON rs.book_id = bi.book_id AND rs.user_id = ",
        );
        query.push_bind(user_id.to_string());
        query.push(" WHERE bi.scheme = ");
        query.push_bind(ISBN_SCHEME);
        query.push(" AND bi.value IN (");
        let mut values = query.separated(", ");
        for isbn in isbns {
            values.push_bind(isbn);
        }
        query.push(") ORDER BY bi.book_id");
        let rows = query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(repository_error)?;
        rows.iter()
            .map(|row| {
                let status: Option<String> = row.try_get("status").map_err(repository_error)?;
                Ok(LocalStatus {
                    book_id: parse_uuid(row.try_get("book_id").map_err(repository_error)?)?,
                    status: status
                        .as_deref()
                        .map(ReadingStatus::from_code)
                        .transpose()?,
                    updated_at: optional_timestamp(row, "updated_at")?,
                })
            })
            .collect()
    }

    async fn apply_remote_status(
        &self,
        user_id: Uuid,
        book_id: Uuid,
        status: ReadingStatus,
        entry: &LibraryEntry,
    ) -> Result<(), DomainError> {
        let at = entry.updated_at.to_rfc3339();
        let mut tx = self.pool.begin().await.map_err(repository_error)?;
        sqlx::query(
            "INSERT INTO reading_status (user_id, book_id, status, updated_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT (user_id, book_id) DO UPDATE SET status = excluded.status, updated_at = excluded.updated_at",
        )
        .bind(user_id.to_string())
        .bind(book_id.to_string())
        .bind(status.code())
        .bind(&at)
        .execute(&mut *tx)
        .await
        .map_err(repository_error)?;
        sqlx::query(
            "INSERT INTO hardcover_books (user_id, book_id, outcome, hardcover_book_id, edition_id, user_book_id, status_updated_at) \
             VALUES (?, ?, 'sent', ?, ?, ?, ?) \
             ON CONFLICT (user_id, book_id) DO UPDATE SET outcome = excluded.outcome, \
             hardcover_book_id = excluded.hardcover_book_id, edition_id = excluded.edition_id, \
             user_book_id = excluded.user_book_id, status_updated_at = excluded.status_updated_at",
        )
        .bind(user_id.to_string())
        .bind(book_id.to_string())
        .bind(entry.book_id)
        .bind(entry.edition_id)
        .bind(entry.user_book_id)
        .bind(&at)
        .execute(&mut *tx)
        .await
        .map_err(repository_error)?;
        tx.commit().await.map_err(repository_error)
    }

    async fn record_pull(&self, user_id: Uuid, through: DateTime<Utc>) -> Result<(), DomainError> {
        sqlx::query("UPDATE hardcover_accounts SET pulled_through = ? WHERE user_id = ?")
            .bind(through.to_rfc3339())
            .bind(user_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(repository_error)?;
        Ok(())
    }
}
