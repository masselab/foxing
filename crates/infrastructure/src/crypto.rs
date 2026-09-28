use base64::prelude::*;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use domain::{DomainError, MessageSigner};
use hmac::{Hmac, Mac};
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::Sha256;
use std::path::Path;
use subtle::ConstantTimeEq;

const MIN_SECRET_LENGTH: usize = 32;
const ENCRYPTED_PREFIX: &str = "enc:v1:";

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone)]
pub struct AppSecret([u8; 32]);

impl std::fmt::Debug for AppSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppSecret(<redacted>)")
    }
}

impl AppSecret {
    pub fn from_passphrase(passphrase: &str) -> Result<Self, DomainError> {
        let trimmed = passphrase.trim();
        if trimmed.chars().count() < MIN_SECRET_LENGTH {
            return Err(DomainError::ValidationError(format!(
                "APP_SECRET must be at least {MIN_SECRET_LENGTH} characters long"
            )));
        }
        Ok(Self(derive_key(trimmed.as_bytes(), b"calibre-app-secret")))
    }

    pub fn load_or_create(path: &Path) -> Result<Self, DomainError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                DomainError::StorageError(format!("Cannot create '{}': {e}", parent.display()))
            })?;
        }

        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        let generated: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        match write_new_private_file(path, generated.as_bytes()) {
            Ok(()) => Self::from_passphrase(&generated),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let stored = std::fs::read_to_string(path).map_err(|e| {
                    DomainError::StorageError(format!(
                        "Cannot read secret file '{}': {e}",
                        path.display()
                    ))
                })?;
                Self::from_passphrase(&stored).map_err(|_| {
                    DomainError::ValidationError(format!(
                        "Secret file '{}' must contain at least {MIN_SECRET_LENGTH} characters",
                        path.display()
                    ))
                })
            }
            Err(error) => Err(DomainError::StorageError(format!(
                "Cannot create secret file '{}': {error}",
                path.display()
            ))),
        }
    }

    fn subkey(&self, purpose: &[u8]) -> [u8; 32] {
        derive_key(&self.0, purpose)
    }
}

fn derive_key(material: &[u8], purpose: &[u8]) -> [u8; 32] {
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(material).expect("HMAC accepts keys of any length");
    mac.update(purpose);
    mac.finalize().into_bytes().into()
}

fn write_new_private_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

#[derive(Clone)]
pub struct HmacSigner {
    key: [u8; 32],
}

impl HmacSigner {
    pub fn new(secret: &AppSecret, purpose: &str) -> Self {
        Self {
            key: secret.subkey(purpose.as_bytes()),
        }
    }
}

impl MessageSigner for HmacSigner {
    fn sign(&self, message: &str) -> String {
        let mut mac =
            <HmacSha256 as Mac>::new_from_slice(&self.key).expect("HMAC accepts 32-byte keys");
        mac.update(message.as_bytes());
        BASE64_URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    }

    fn verify(&self, message: &str, signature: &str) -> bool {
        self.sign(message)
            .as_bytes()
            .ct_eq(signature.as_bytes())
            .into()
    }
}

#[derive(Clone)]
pub struct SecretCipher {
    cipher: ChaCha20Poly1305,
}

impl SecretCipher {
    pub fn new(secret: &AppSecret, purpose: &str) -> Self {
        let key = secret.subkey(purpose.as_bytes());
        Self {
            cipher: ChaCha20Poly1305::new(Key::from_slice(&key)),
        }
    }

    pub fn is_encrypted(stored: &str) -> bool {
        stored.starts_with(ENCRYPTED_PREFIX)
    }

    pub fn encrypt(&self, plaintext: &str) -> Result<String, DomainError> {
        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut nonce_bytes);
        let ciphertext = self
            .cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_bytes())
            .map_err(|_| DomainError::SecurityError("Secret encryption failed".to_string()))?;
        Ok(format!(
            "{ENCRYPTED_PREFIX}{}:{}",
            BASE64_STANDARD_NO_PAD.encode(nonce_bytes),
            BASE64_STANDARD_NO_PAD.encode(ciphertext)
        ))
    }

    pub fn decrypt(&self, stored: &str) -> Result<String, DomainError> {
        let payload = stored.strip_prefix(ENCRYPTED_PREFIX).ok_or_else(|| {
            DomainError::SecurityError("Stored secret is not encrypted".to_string())
        })?;
        let (nonce_b64, ciphertext_b64) = payload
            .split_once(':')
            .ok_or_else(|| DomainError::SecurityError("Malformed encrypted secret".to_string()))?;
        let nonce_bytes = BASE64_STANDARD_NO_PAD
            .decode(nonce_b64)
            .map_err(|_| DomainError::SecurityError("Malformed secret nonce".to_string()))?;
        if nonce_bytes.len() != 12 {
            return Err(DomainError::SecurityError(
                "Malformed secret nonce".to_string(),
            ));
        }
        let ciphertext = BASE64_STANDARD_NO_PAD
            .decode(ciphertext_b64)
            .map_err(|_| DomainError::SecurityError("Malformed secret ciphertext".to_string()))?;
        let plaintext = self
            .cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
            .map_err(|_| {
                DomainError::SecurityError(
                    "Stored secret cannot be decrypted: APP_SECRET changed or data is corrupted"
                        .to_string(),
                )
            })?;
        String::from_utf8(plaintext)
            .map_err(|_| DomainError::SecurityError("Decrypted secret is not UTF-8".to_string()))
    }
}
