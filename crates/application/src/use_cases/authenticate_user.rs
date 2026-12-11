use crate::use_cases::login_attempts::{LoginAttemptLimiter, LoginAttemptPolicy};
use chrono::Utc;
use domain::{DomainError, PasswordHasher, PasswordVerification, User, UserRepository};
use std::sync::Arc;

pub struct AuthenticateUserUseCase {
    user_repo: Arc<dyn UserRepository>,
    password_hasher: Arc<dyn PasswordHasher>,
    attempts: LoginAttemptLimiter,
}

impl AuthenticateUserUseCase {
    pub fn new(
        user_repo: Arc<dyn UserRepository>,
        password_hasher: Arc<dyn PasswordHasher>,
    ) -> Self {
        Self::with_attempt_policy(user_repo, password_hasher, LoginAttemptPolicy::STANDARD)
    }

    pub fn with_attempt_policy(
        user_repo: Arc<dyn UserRepository>,
        password_hasher: Arc<dyn PasswordHasher>,
        policy: LoginAttemptPolicy,
    ) -> Self {
        Self {
            user_repo,
            password_hasher,
            attempts: LoginAttemptLimiter::new(policy),
        }
    }

    pub async fn execute(&self, username: &str, password: &str) -> Result<User, DomainError> {
        let trimmed_username = username.trim();
        if trimmed_username.is_empty() || password.is_empty() {
            return Err(DomainError::AuthenticationError(
                "Username and password are required".to_string(),
            ));
        }
        self.attempts.begin_attempt(trimmed_username, Utc::now())?;
        match self.verify(trimmed_username, password).await {
            Ok(user) => {
                self.attempts.record_success(trimmed_username)?;
                Ok(user)
            }
            Err(busy @ DomainError::ServiceBusy { .. }) => {
                self.attempts.forgive_attempt(trimmed_username)?;
                Err(busy)
            }
            Err(error) => Err(error),
        }
    }

    async fn verify(&self, trimmed_username: &str, password: &str) -> Result<User, DomainError> {
        let Some(mut user) = self.user_repo.get_by_username(trimmed_username).await? else {
            self.password_hasher.verify_against_decoy(password).await?;
            return Err(DomainError::AuthenticationError(
                "Invalid username or password".to_string(),
            ));
        };

        match self
            .password_hasher
            .verify_password(password, &user.password_hash)
            .await?
        {
            PasswordVerification::Invalid => Err(DomainError::AuthenticationError(
                "Invalid username or password".to_string(),
            )),
            PasswordVerification::Valid => Ok(user),
            PasswordVerification::ValidNeedsRehash => {
                let rehashed = self.password_hasher.hash_password(password).await?;
                if !self
                    .user_repo
                    .update_password_hash(user.id, &rehashed)
                    .await?
                {
                    return Err(DomainError::AuthenticationError(
                        "Invalid username or password".to_string(),
                    ));
                }
                user.password_hash = rehashed;
                Ok(user)
            }
        }
    }
}
