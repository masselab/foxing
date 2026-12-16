use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier as _, SaltString};
use argon2::Argon2;
use async_trait::async_trait;
use domain::{
    AppPasswordGenerator, AppPasswordSecret, DomainError, KoreaderKeyDigests, PasswordHasher,
    PasswordVerification, SessionToken, SessionTokenService, APP_PASSWORD_ALPHABET,
    APP_PASSWORD_CHARS,
};
use md5::Md5;
use rand::rngs::OsRng;
use rand::{Rng, RngCore};
use sha2::{Digest, Sha256};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;

const LEGACY_SHA256_PREFIX: &str = "sha256:";

const MAX_CONCURRENT_PASSWORD_HASHES: usize = 4;

pub const PASSWORD_HASH_QUEUE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct Argon2PasswordHasher {
    permits: Arc<Semaphore>,
    queue_timeout: Duration,
}

impl Argon2PasswordHasher {
    pub fn new() -> Self {
        Self::with_limits(MAX_CONCURRENT_PASSWORD_HASHES, PASSWORD_HASH_QUEUE_TIMEOUT)
    }

    pub fn with_limits(max_concurrent_hashes: usize, queue_timeout: Duration) -> Self {
        Self {
            permits: Arc::new(Semaphore::new(max_concurrent_hashes)),
            queue_timeout,
        }
    }

    fn busy(&self) -> DomainError {
        DomainError::ServiceBusy {
            retry_after_seconds: self.queue_timeout.as_secs_f64().ceil() as u64,
        }
    }

    async fn run_bounded<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, DomainError> {
        let permit = tokio::time::timeout(self.queue_timeout, self.permits.clone().acquire_owned())
            .await
            .map_err(|_| self.busy())?
            .map_err(|e| DomainError::Internal(format!("Password hashing pool closed: {e}")))?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(|e| DomainError::Internal(format!("Password hashing task failed: {e}")))
    }
}

impl Default for Argon2PasswordHasher {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl PasswordHasher for Argon2PasswordHasher {
    async fn hash_password(&self, password: &str) -> Result<String, DomainError> {
        let password = password.to_string();
        self.run_bounded(move || hash_with_argon2(&password))
            .await?
    }

    async fn verify_password(
        &self,
        password: &str,
        stored_hash: &str,
    ) -> Result<PasswordVerification, DomainError> {
        let password = password.to_string();
        let stored_hash = stored_hash.to_string();
        self.run_bounded(move || verify_with_argon2(&password, &stored_hash))
            .await
    }

    async fn verify_against_decoy(&self, password: &str) -> Result<(), DomainError> {
        let password = password.to_string();
        self.run_bounded(move || verify_decoy(&password)).await
    }
}

fn hash_with_argon2(password: &str) -> Result<String, DomainError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|e| DomainError::Internal(format!("Password hashing failed: {e}")))
}

fn verify_with_argon2(password: &str, stored_hash: &str) -> PasswordVerification {
    if stored_hash.starts_with(LEGACY_SHA256_PREFIX) {
        return if verify_legacy_sha256(password, stored_hash) {
            PasswordVerification::ValidNeedsRehash
        } else {
            PasswordVerification::Invalid
        };
    }

    let Ok(parsed) = PasswordHash::new(stored_hash) else {
        return PasswordVerification::Invalid;
    };
    if Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_err()
    {
        return PasswordVerification::Invalid;
    }

    let uses_current_parameters = parsed.algorithm == argon2::ARGON2ID_IDENT
        && argon2::Params::try_from(&parsed)
            .map(|params| {
                let current = argon2::Params::default();
                params.m_cost() == current.m_cost()
                    && params.t_cost() == current.t_cost()
                    && params.p_cost() == current.p_cost()
            })
            .unwrap_or(false);
    if uses_current_parameters {
        PasswordVerification::Valid
    } else {
        PasswordVerification::ValidNeedsRehash
    }
}

fn verify_decoy(password: &str) {
    let decoy = DECOY_HASH.get_or_init(|| {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(b"decoy-password-never-issued", &salt)
            .map(|hash| hash.to_string())
            .ok()
    });
    let decoy_hash = decoy
        .as_deref()
        .and_then(|encoded| PasswordHash::new(encoded).ok());
    if let Some(parsed) = decoy_hash {
        let decoy_outcome = Argon2::default().verify_password(password.as_bytes(), &parsed);
        std::hint::black_box(decoy_outcome.is_ok());
    }
}

static DECOY_HASH: OnceLock<Option<String>> = OnceLock::new();

fn verify_legacy_sha256(password: &str, stored_hash: &str) -> bool {
    let mut parts = stored_hash.splitn(3, ':');
    let (Some(_), Some(salt), Some(expected_hex)) = (parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(password.as_bytes());
    let actual_hex = format!("{:x}", hasher.finalize());
    actual_hex.as_bytes().ct_eq(expected_hex.as_bytes()).into()
}

#[derive(Clone, Default)]
pub struct RandomSessionTokenService;

impl RandomSessionTokenService {
    pub fn new() -> Self {
        Self
    }
}

impl SessionTokenService for RandomSessionTokenService {
    fn generate(&self) -> SessionToken {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        SessionToken::new(hex).expect("32 random bytes always encode to 64 hex characters")
    }

    fn digest(&self, token: &SessionToken) -> String {
        format!("{:x}", Sha256::digest(token.as_str().as_bytes()))
    }
}

#[derive(Clone, Default)]
pub struct RandomAppPasswordGenerator;

impl RandomAppPasswordGenerator {
    pub fn new() -> Self {
        Self
    }
}

impl AppPasswordGenerator for RandomAppPasswordGenerator {
    fn generate(&self) -> AppPasswordSecret {
        let raw: String = (0..APP_PASSWORD_CHARS)
            .map(|_| {
                char::from(APP_PASSWORD_ALPHABET[OsRng.gen_range(0..APP_PASSWORD_ALPHABET.len())])
            })
            .collect();
        AppPasswordSecret::parse(&raw).expect("characters drawn from the app password alphabet")
    }

    fn digest(&self, secret: &AppPasswordSecret) -> String {
        format!("{:x}", Sha256::digest(secret.as_str().as_bytes()))
    }

    fn koreader_key_digests(&self, secret: &AppPasswordSecret) -> KoreaderKeyDigests {
        let koreader_key = |typed: &str| format!("{:x}", Md5::digest(typed.as_bytes()));
        KoreaderKeyDigests {
            grouped: self.koreader_key_digest(&koreader_key(&secret.grouped())),
            compact: self.koreader_key_digest(&koreader_key(secret.as_str())),
        }
    }

    fn koreader_key_digest(&self, presented_key: &str) -> String {
        let key = presented_key.trim().to_ascii_lowercase();
        format!("{:x}", Sha256::digest(key.as_bytes()))
    }
}
