use crate::use_cases::login_attempts::{
    ClientAttemptLimiter, LoginAttemptLimiter, LoginThrottlePolicy, SignInClient,
};
use chrono::Utc;
use domain::{DomainError, PasswordHasher, PasswordVerification, User, UserRepository};
use std::sync::Arc;

pub struct AuthenticateUserUseCase {
    user_repo: Arc<dyn UserRepository>,
    password_hasher: Arc<dyn PasswordHasher>,
    attempts: LoginAttemptLimiter,
    client_attempts: ClientAttemptLimiter,
}

impl AuthenticateUserUseCase {
    pub fn new(
        user_repo: Arc<dyn UserRepository>,
        password_hasher: Arc<dyn PasswordHasher>,
    ) -> Self {
        Self::with_throttle_policy(user_repo, password_hasher, LoginThrottlePolicy::STANDARD)
    }

    pub fn with_throttle_policy(
        user_repo: Arc<dyn UserRepository>,
        password_hasher: Arc<dyn PasswordHasher>,
        policy: LoginThrottlePolicy,
    ) -> Self {
        Self {
            user_repo,
            password_hasher,
            attempts: LoginAttemptLimiter::new(policy.per_username),
            client_attempts: ClientAttemptLimiter::new(policy.per_client),
        }
    }

    pub async fn execute(
        &self,
        username: &str,
        password: &str,
        client: impl Into<SignInClient>,
    ) -> Result<User, DomainError> {
        let trimmed_username = username.trim();
        if trimmed_username.is_empty() || password.is_empty() {
            return Err(DomainError::AuthenticationError(
                "Username and password are required".to_string(),
            ));
        }
        let now = Utc::now();
        let admission = self.client_attempts.begin_sign_in(client.into(), now)?;
        if let Err(locked) = self.attempts.begin_attempt(trimmed_username, now) {
            self.client_attempts.forgive_attempt(admission)?;
            return Err(locked);
        }
        match self.verify(trimmed_username, password).await {
            Ok(user) => {
                self.attempts.record_success(trimmed_username)?;
                self.client_attempts.forgive_attempt(admission)?;
                Ok(user)
            }
            Err(busy @ DomainError::ServiceBusy { .. }) => {
                self.attempts.forgive_attempt(trimmed_username)?;
                self.client_attempts.forgive_attempt(admission)?;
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
                user.password_hash = self.password_hasher.hash_password(password).await?;
                self.user_repo.save(&user).await?;
                Ok(user)
            }
        }
    }
}
