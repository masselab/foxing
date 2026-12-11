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
        let user = self
            .prepare_user(username.into(), password.into(), role)
            .await?;
        if self
            .user_repo
            .get_by_username(&user.username)
            .await?
            .is_some()
        {
            return Err(DomainError::Conflict("Username already taken".to_string()));
        }
        self.user_repo.save(&user).await?;
        Ok(user)
    }

    pub async fn execute_first_admin(
        &self,
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Result<Option<User>, DomainError> {
        let user = self
            .prepare_user(username.into(), password.into(), UserRole::Admin)
            .await?;
        let inserted = self.user_repo.insert_if_no_users(&user).await?;
        Ok(inserted.then_some(user))
    }

    async fn prepare_user(
        &self,
        username: String,
        password: String,
        role: UserRole,
    ) -> Result<User, DomainError> {
        validate_password(&password)?;
        let password_hash = self.password_hasher.hash_password(&password).await?;
        User::new(username.trim(), password_hash, role)
    }
}

pub fn validate_password(password: &str) -> Result<(), DomainError> {
    let password_length = password.chars().count();
    if password_length < 6 {
        return Err(DomainError::ValidationError(
            "Password must be at least 6 characters long".to_string(),
        ));
    }
    if password_length > 128 {
        return Err(DomainError::ValidationError(
            "Password cannot exceed 128 characters".to_string(),
        ));
    }
    Ok(())
}
