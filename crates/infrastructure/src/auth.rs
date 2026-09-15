use domain::PasswordHasher;
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct Sha256PasswordHasher;

impl Sha256PasswordHasher {
    pub fn new() -> Self {
        Self
    }
}

impl PasswordHasher for Sha256PasswordHasher {
    fn hash_password(&self, password: &str) -> String {
        hash_password(password)
    }

    fn verify_password(&self, password: &str, stored_hash: &str) -> bool {
        verify_password(password, stored_hash)
    }
}

pub fn hash_password(password: &str) -> String {
    let salt = Uuid::new_v4().simple().to_string();
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(password.as_bytes());
    let digest = hasher.finalize();
    format!("sha256:{salt}:{:x}", digest)
}

pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    let parts: Vec<&str> = stored_hash.split(':').collect();
    if parts.len() != 3 || parts[0] != "sha256" {
        return false;
    }
    let salt = parts[1];
    let expected_hex = parts[2];

    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(password.as_bytes());
    let actual_digest = hasher.finalize();
    let actual_hex = format!("{:x}", actual_digest);

    actual_hex == expected_hex
}
