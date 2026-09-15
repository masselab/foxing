use domain::{DomainError, PasswordHasher, User, UserRepository};
use std::sync::Arc;

pub struct AuthenticateUserUseCase {
    user_repo: Arc<dyn UserRepository>,
    password_hasher: Arc<dyn PasswordHasher>,
}

impl AuthenticateUserUseCase {
    pub fn new(
        user_repo: Arc<dyn UserRepository>,
        password_hasher: Arc<dyn PasswordHasher>,
    ) -> Self {
        Self {
            user_repo,
            password_hasher,
        }
    }

    pub async fn execute(&self, username: &str, password: &str) -> Result<User, DomainError> {
        let trimmed_username = username.trim();
        if trimmed_username.is_empty() || password.is_empty() {
            return Err(DomainError::AuthenticationError(
                "Username and password are required".to_string(),
            ));
        }

        let user = self
            .user_repo
            .get_by_username(trimmed_username)
            .await?
            .ok_or_else(|| {
                DomainError::AuthenticationError("Invalid username or password".to_string())
            })?;

        if !self.password_hasher.verify_password(password, &user.password_hash) {
            return Err(DomainError::AuthenticationError(
                "Invalid username or password".to_string(),
            ));
        }

        Ok(user)
    }
}
