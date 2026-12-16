use crate::entities::User;
use crate::errors::DomainError;
use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

pub const NO_PASSWORD_HASH: &str = "!no-password";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordVerification {
    Valid,
    ValidNeedsRehash,
    Invalid,
}

#[async_trait]
pub trait PasswordHasher: Send + Sync {
    async fn hash_password(&self, password: &str) -> Result<String, DomainError>;
    async fn verify_password(
        &self,
        password: &str,
        stored_hash: &str,
    ) -> Result<PasswordVerification, DomainError>;
    async fn verify_against_decoy(&self, password: &str) -> Result<(), DomainError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionToken(String);

impl SessionToken {
    pub fn new(raw: impl Into<String>) -> Result<Self, DomainError> {
        let raw = raw.into();
        let is_well_formed = raw.len() == 64 && raw.chars().all(|c| c.is_ascii_hexdigit());
        if !is_well_formed {
            return Err(DomainError::AuthenticationError(
                "Malformed session token".to_string(),
            ));
        }
        Ok(Self(raw))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(String);

impl SessionId {
    pub fn from_token_digest(token_digest: impl Into<String>) -> Result<Self, DomainError> {
        let token_digest = token_digest.into();
        if token_digest.trim().is_empty() {
            return Err(DomainError::ValidationError(
                "Session token digest cannot be empty".to_string(),
            ));
        }
        Ok(Self(token_digest))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub token_hash: String,
    pub user_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

impl Session {
    pub fn new(
        token_hash: impl Into<String>,
        user_id: Uuid,
        ttl: Duration,
    ) -> Result<Self, DomainError> {
        let token_hash = token_hash.into();
        if token_hash.trim().is_empty() {
            return Err(DomainError::ValidationError(
                "Session token hash cannot be empty".to_string(),
            ));
        }
        if ttl <= Duration::zero() {
            return Err(DomainError::ValidationError(
                "Session lifetime must be positive".to_string(),
            ));
        }
        let created_at = Utc::now();
        Ok(Self {
            token_hash,
            user_id,
            created_at,
            expires_at: created_at + ttl,
        })
    }
}

pub trait MessageSigner: Send + Sync {
    fn sign(&self, message: &str) -> String;
    fn verify(&self, message: &str, signature: &str) -> bool;
}

pub trait SessionTokenService: Send + Sync {
    fn generate(&self) -> SessionToken;
    fn digest(&self, token: &SessionToken) -> String;
}

#[async_trait]
pub trait SessionRepository: Send + Sync {
    async fn insert(&self, session: &Session) -> Result<(), DomainError>;
    async fn find_active_user(
        &self,
        token_hash: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<User>, DomainError>;
    async fn delete(&self, token_hash: &str) -> Result<(), DomainError>;
    async fn delete_expired(&self, now: DateTime<Utc>) -> Result<u64, DomainError>;
    async fn delete_for_user(
        &self,
        user_id: Uuid,
        keep_token_hash: Option<&str>,
    ) -> Result<u64, DomainError>;
}

pub const APP_PASSWORD_ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
pub const APP_PASSWORD_CHARS: usize = 24;
pub const APP_PASSWORD_GROUP_CHARS: usize = 4;
pub const APP_PASSWORD_LABEL_MAX_CHARS: usize = 50;
pub const APP_PASSWORDS_PER_USER: u32 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPasswordSecret(String);

impl AppPasswordSecret {
    pub fn parse(raw: &str) -> Option<Self> {
        let normalized: String = raw
            .chars()
            .filter(|c| *c != '-' && !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let well_formed = normalized.len() == APP_PASSWORD_CHARS
            && normalized
                .bytes()
                .all(|b| APP_PASSWORD_ALPHABET.contains(&b));
        well_formed.then_some(Self(normalized))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn grouped(&self) -> String {
        self.0
            .as_bytes()
            .chunks(APP_PASSWORD_GROUP_CHARS)
            .map(|group| String::from_utf8_lossy(group).into_owned())
            .collect::<Vec<_>>()
            .join("-")
    }
}

pub trait AppPasswordGenerator: Send + Sync {
    fn generate(&self) -> AppPasswordSecret;
    fn digest(&self, secret: &AppPasswordSecret) -> String;
    fn koreader_key_digests(&self, secret: &AppPasswordSecret) -> KoreaderKeyDigests;
    fn koreader_key_digest(&self, presented_key: &str) -> String;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KoreaderKeyDigests {
    pub grouped: String,
    pub compact: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPassword {
    pub id: Uuid,
    pub user_id: Uuid,
    pub label: String,
    pub token_hash: String,
    pub koreader_keys: Option<KoreaderKeyDigests>,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}

impl AppPassword {
    pub fn new(
        user_id: Uuid,
        label: &str,
        token_hash: impl Into<String>,
        koreader_keys: KoreaderKeyDigests,
    ) -> Result<Self, DomainError> {
        let label = label.trim();
        if label.is_empty() || label.chars().count() > APP_PASSWORD_LABEL_MAX_CHARS {
            return Err(DomainError::ValidationError(format!(
                "An app password name has 1 to {APP_PASSWORD_LABEL_MAX_CHARS} characters"
            )));
        }
        if label.chars().any(char::is_control) {
            return Err(DomainError::ValidationError(
                "An app password name cannot contain control characters".to_string(),
            ));
        }
        let token_hash = token_hash.into();
        if token_hash.trim().is_empty() {
            return Err(DomainError::ValidationError(
                "App password hash cannot be empty".to_string(),
            ));
        }
        Ok(Self {
            id: Uuid::new_v4(),
            user_id,
            label: label.to_string(),
            token_hash,
            koreader_keys: Some(koreader_keys),
            created_at: Utc::now(),
            last_used_at: None,
        })
    }
}

#[async_trait]
pub trait AppPasswordRepository: Send + Sync {
    async fn insert_within_limit(
        &self,
        app_password: &AppPassword,
        limit: u32,
    ) -> Result<bool, DomainError>;
    async fn list_for_user(&self, user_id: Uuid) -> Result<Vec<AppPassword>, DomainError>;
    async fn find_by_hash(&self, token_hash: &str) -> Result<Option<AppPassword>, DomainError>;
    async fn find_by_koreader_key(
        &self,
        key_hash: &str,
    ) -> Result<Option<AppPassword>, DomainError>;
    async fn delete_for_user(&self, user_id: Uuid, id: Uuid) -> Result<bool, DomainError>;
    async fn delete_all_for_user(&self, user_id: Uuid) -> Result<(), DomainError>;
    async fn record_use(
        &self,
        id: Uuid,
        now: DateTime<Utc>,
        unless_used_since: DateTime<Utc>,
    ) -> Result<(), DomainError>;
}
