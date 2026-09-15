pub trait PasswordHasher: Send + Sync {
    fn hash_password(&self, password: &str) -> String;
    fn verify_password(&self, password: &str, stored_hash: &str) -> bool;
}
