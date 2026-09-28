use domain::{DomainError, PasswordHasher, User, UserRepository, UserRole};
use std::sync::Arc;

pub struct CreateUserUseCase {
    user_repo: Arc<dyn UserRepository>,
    password_hasher: Arc<dyn PasswordHasher>,
}

impl CreateUserUseCase {
    pub fn new(
        user_repo: Arc<dyn UserRepository>,
        password_hasher: Arc<dyn PasswordHasher>,
    ) -> Self {
        Self {
            user_repo,
            password_hasher,
        }
    }

    pub async fn execute(
        &self,
        username: impl Into<String>,
        password: impl Into<String>,
        role: UserRole,
    ) -> Result<User, DomainError> {
        let username = username.into();
        let trimmed_username = username.trim().to_string();
        let password = password.into();

        if password.chars().count() < 6 {
            return Err(DomainError::ValidationError(
                "Password must be at least 6 characters long".to_string(),
            ));
        }

        if password.chars().count() > 128 {
            return Err(DomainError::ValidationError(
                "Password cannot exceed 128 characters".to_string(),
            ));
        }

        if self.user_repo.get_by_username(&trimmed_username).await?.is_some() {
            return Err(DomainError::ValidationError(
                "Username already taken".to_string(),
            ));
        }

        let password_hash = self.password_hasher.hash_password(&password)?;
        let user = User::new(trimmed_username, password_hash, role)?;

        self.user_repo.save(&user).await?;

        Ok(user)
    }
}
