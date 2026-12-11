use crate::entities::User;
use crate::errors::DomainError;
use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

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
