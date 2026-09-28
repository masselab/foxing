use domain::{DomainError, PasswordHasher, PasswordVerification, User, UserRepository};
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

        let Some(mut user) = self.user_repo.get_by_username(trimmed_username).await? else {
            self.password_hasher.verify_against_decoy(password);
            return Err(DomainError::AuthenticationError(
                "Invalid username or password".to_string(),
            ));
        };

        match self.password_hasher.verify_password(password, &user.password_hash) {
            PasswordVerification::Invalid => Err(DomainError::AuthenticationError(
                "Invalid username or password".to_string(),
            )),
            PasswordVerification::Valid => Ok(user),
            PasswordVerification::ValidNeedsRehash => {
                user.password_hash = self.password_hasher.hash_password(password)?;
                self.user_repo.save(&user).await?;
                Ok(user)
            }
        }
    }
}
