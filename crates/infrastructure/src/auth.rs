use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier as _, SaltString};
use argon2::Argon2;
use domain::{DomainError, PasswordHasher, PasswordVerification, SessionToken, SessionTokenService};
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;
use subtle::ConstantTimeEq;

const LEGACY_SHA256_PREFIX: &str = "sha256:";

#[derive(Clone, Default)]
pub struct Argon2PasswordHasher;

impl Argon2PasswordHasher {
    pub fn new() -> Self {
        Self
    }
}

impl PasswordHasher for Argon2PasswordHasher {
    fn hash_password(&self, password: &str) -> Result<String, DomainError> {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|e| DomainError::Internal(format!("Password hashing failed: {e}")))
    }

    fn verify_password(&self, password: &str, stored_hash: &str) -> PasswordVerification {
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

    fn verify_against_decoy(&self, password: &str) {
        let decoy = DECOY_HASH.get_or_init(|| {
            let salt = SaltString::generate(&mut OsRng);
            Argon2::default()
                .hash_password(b"decoy-password-never-issued", &salt)
                .map(|hash| hash.to_string())
                .ok()
        });
        let decoy_hash = decoy.as_deref().and_then(|encoded| PasswordHash::new(encoded).ok());
        if let Some(parsed) = decoy_hash {
            let decoy_outcome = Argon2::default().verify_password(password.as_bytes(), &parsed);
            std::hint::black_box(decoy_outcome.is_ok());
        }
    }
}

static DECOY_HASH: OnceLock<Option<String>> = OnceLock::new();

fn verify_legacy_sha256(password: &str, stored_hash: &str) -> bool {
    let mut parts = stored_hash.splitn(3, ':');
    let (Some(_), Some(salt), Some(expected_hex)) = (parts.next(), parts.next(), parts.next()) else {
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
