use crate::crypto::SecretCipher;
use async_trait::async_trait;
use chrono::DateTime;
use domain::{DomainError, EmailAddress, SmtpConfig, SmtpConfigRepository, SmtpEncryption};
use sqlx::{Row, SqlitePool};
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone)]
pub struct SqliteSmtpConfigRepository {
    pool: SqlitePool,
    cipher: SecretCipher,
}

impl SqliteSmtpConfigRepository {
    pub fn new(pool: SqlitePool, cipher: SecretCipher) -> Self {
        Self { pool, cipher }
    }

    pub async fn encrypt_legacy_plaintext_passwords(&self) -> Result<u64, DomainError> {
        let rows = sqlx::query("SELECT id, password FROM smtp_configs")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        let mut migrated = 0;
        for row in rows {
            let id: String = row.get("id");
            let stored: String = row.get("password");
            if SecretCipher::is_encrypted(&stored) {
                continue;
            }
            sqlx::query("UPDATE smtp_configs SET password = ? WHERE id = ?")
                .bind(self.cipher.encrypt(&stored)?)
                .bind(id)
                .execute(&self.pool)
                .await
                .map_err(|e| DomainError::RepositoryError(e.to_string()))?;
            migrated += 1;
        }
        Ok(migrated)
    }

    fn reveal_password(&self, stored: String) -> Result<String, DomainError> {
        if SecretCipher::is_encrypted(&stored) {
            self.cipher.decrypt(&stored)
        } else {
            Ok(stored)
        }
    }
}

#[async_trait]
impl SmtpConfigRepository for SqliteSmtpConfigRepository {
    async fn get_config(&self) -> Result<Option<SmtpConfig>, DomainError> {
        let row = sqlx::query(
            "SELECT id, host, port, username, password, encryption, sender_email, sender_name, updated_at FROM smtp_configs LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        if let Some(r) = row {
            let id_str: String = r.get("id");
            let id = Uuid::parse_str(&id_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid UUID: {e}")))?;
            let host: String = r.get("host");
            let port_i64: i64 = r.get("port");
            let port = u16::try_from(port_i64)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid port: {e}")))?;
            let username: String = r.get("username");
            let password = self.reveal_password(r.get("password"))?;
            let enc_str: String = r.get("encryption");
            let encryption = SmtpEncryption::from_str(&enc_str)?;
            let sender_email: String = r.get("sender_email");
            let sender_name: Option<String> = r.get("sender_name");
            let updated_at_str: String = r.get("updated_at");
            let updated_at = DateTime::from_str(&updated_at_str)
                .map_err(|e| DomainError::RepositoryError(format!("Invalid timestamp: {e}")))?;

            Ok(Some(SmtpConfig {
                id,
                host,
                port,
                username,
                password,
                encryption,
                sender_email: EmailAddress::parse(&sender_email)?,
                sender_name,
                updated_at,
            }))
        } else {
            Ok(None)
        }
    }

    async fn save_config(&self, config: &SmtpConfig) -> Result<(), DomainError> {
        let encrypted_password = self.cipher.encrypt(&config.password)?;
        sqlx::query(
            r#"INSERT INTO smtp_configs (id, host, port, username, password, encryption, sender_email, sender_name, updated_at)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
               ON CONFLICT(id) DO UPDATE SET
                   host = excluded.host,
                   port = excluded.port,
                   username = excluded.username,
                   password = excluded.password,
                   encryption = excluded.encryption,
                   sender_email = excluded.sender_email,
                   sender_name = excluded.sender_name,
                   updated_at = excluded.updated_at"#,
        )
        .bind(config.id.to_string())
        .bind(&config.host)
        .bind(i64::from(config.port))
        .bind(&config.username)
        .bind(encrypted_password)
        .bind(config.encryption.to_string())
        .bind(config.sender_email.as_str())
        .bind(&config.sender_name)
        .bind(config.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(|e| DomainError::RepositoryError(e.to_string()))?;

        Ok(())
    }
}
