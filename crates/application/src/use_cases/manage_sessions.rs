use crate::use_cases::{AuthenticateUserUseCase, CreateUserUseCase, SignInClient};
use chrono::{DateTime, Duration, Utc};
use domain::{
    DomainError, Session, SessionId, SessionRepository, SessionToken, SessionTokenService, User,
    UserRepository,
};
use std::sync::Arc;

pub struct IssuedSession {
    pub user: User,
    pub token: SessionToken,
    pub expires_at: DateTime<Utc>,
}

pub struct LoginUseCase {
    authenticate: Arc<AuthenticateUserUseCase>,
    sessions: Arc<dyn SessionRepository>,
    tokens: Arc<dyn SessionTokenService>,
    ttl: Duration,
}

impl LoginUseCase {
    pub fn new(
        authenticate: Arc<AuthenticateUserUseCase>,
        sessions: Arc<dyn SessionRepository>,
        tokens: Arc<dyn SessionTokenService>,
        ttl: Duration,
    ) -> Self {
        Self {
            authenticate,
            sessions,
            tokens,
            ttl,
        }
    }

    pub async fn execute(
        &self,
        username: &str,
        password: &str,
        client: impl Into<SignInClient>,
    ) -> Result<IssuedSession, DomainError> {
        let user = self.authenticate.execute(username, password, client).await?;
        let token = self.tokens.generate();
        let session = Session::new(self.tokens.digest(&token), user.id, self.ttl)?;
        self.sessions.delete_expired(Utc::now()).await?;
        self.sessions.insert(&session).await?;
        Ok(IssuedSession {
            user,
            token,
            expires_at: session.expires_at,
        })
    }
}

pub struct ResolvedSession {
    pub user: User,
    pub session_id: SessionId,
}

pub struct ResolveSessionUseCase {
    sessions: Arc<dyn SessionRepository>,
    tokens: Arc<dyn SessionTokenService>,
}

impl ResolveSessionUseCase {
    pub fn new(sessions: Arc<dyn SessionRepository>, tokens: Arc<dyn SessionTokenService>) -> Self {
        Self { sessions, tokens }
    }

    pub async fn execute(&self, raw_token: &str) -> Result<Option<ResolvedSession>, DomainError> {
        let Ok(token) = SessionToken::new(raw_token) else {
            return Ok(None);
        };
        let digest = self.tokens.digest(&token);
        let Some(user) = self.sessions.find_active_user(&digest, Utc::now()).await? else {
            return Ok(None);
        };
        Ok(Some(ResolvedSession {
            user,
            session_id: SessionId::from_token_digest(digest)?,
        }))
    }
}

pub struct LogoutUseCase {
    sessions: Arc<dyn SessionRepository>,
    tokens: Arc<dyn SessionTokenService>,
}

impl LogoutUseCase {
    pub fn new(sessions: Arc<dyn SessionRepository>, tokens: Arc<dyn SessionTokenService>) -> Self {
        Self { sessions, tokens }
    }

    pub async fn execute(&self, raw_token: &str) -> Result<(), DomainError> {
        let Ok(token) = SessionToken::new(raw_token) else {
            return Ok(());
        };
        self.sessions.delete(&self.tokens.digest(&token)).await
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminBootstrapOutcome {
    Created(User),
    UsersAlreadyExist,
}

pub struct BootstrapAdminUseCase {
    create_user: Arc<CreateUserUseCase>,
}

impl BootstrapAdminUseCase {
    pub fn new(create_user: Arc<CreateUserUseCase>) -> Self {
        Self { create_user }
    }

    pub async fn execute(
        &self,
        username: &str,
        password: &str,
    ) -> Result<AdminBootstrapOutcome, DomainError> {
        match self
            .create_user
            .execute_first_admin(username, password)
            .await?
        {
            Some(admin) => Ok(AdminBootstrapOutcome::Created(admin)),
            None => Ok(AdminBootstrapOutcome::UsersAlreadyExist),
        }
    }
}

pub struct AccountDirectoryUseCase {
    user_repo: Arc<dyn UserRepository>,
}

impl AccountDirectoryUseCase {
    pub fn new(user_repo: Arc<dyn UserRepository>) -> Self {
        Self { user_repo }
    }

    pub async fn has_accounts(&self) -> Result<bool, DomainError> {
        Ok(self.user_repo.count().await? > 0)
    }
}
