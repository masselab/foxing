use crate::use_cases::IssuedSession;
use chrono::{Duration, Utc};
use domain::{
    DomainError, Session, SessionRepository, SessionTokenService, User, UserRepository, UserRole,
    NO_PASSWORD_HASH,
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyRole {
    Admin,
    Member,
    Unmanaged,
}

pub struct ProxySignInUseCase {
    users: Arc<dyn UserRepository>,
    sessions: Arc<dyn SessionRepository>,
    tokens: Arc<dyn SessionTokenService>,
    ttl: Duration,
}

impl ProxySignInUseCase {
    pub fn new(
        users: Arc<dyn UserRepository>,
        sessions: Arc<dyn SessionRepository>,
        tokens: Arc<dyn SessionTokenService>,
        ttl: Duration,
    ) -> Self {
        Self {
            users,
            sessions,
            tokens,
            ttl,
        }
    }

    pub async fn execute(
        &self,
        username: &str,
        role: ProxyRole,
    ) -> Result<IssuedSession, DomainError> {
        let user = match self.users.get_by_username(username.trim()).await? {
            Some(existing) => self.synchronize_role(existing, role).await?,
            None => self.provision(username, role).await?,
        };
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

    async fn provision(&self, username: &str, role: ProxyRole) -> Result<User, DomainError> {
        let role = match role {
            ProxyRole::Admin => UserRole::Admin,
            ProxyRole::Member | ProxyRole::Unmanaged => UserRole::Member,
        };
        let user = User::new(username, NO_PASSWORD_HASH, role)?;
        match self.users.save(&user).await {
            Ok(()) => {
                tracing::info!(
                    "Created account '{}' ({role}) for a user signed in by the trusted proxy.",
                    user.username
                );
                Ok(user)
            }
            Err(error) => self
                .users
                .get_by_username(&user.username)
                .await?
                .ok_or(error),
        }
    }

    pub async fn synchronize_role(&self, user: User, role: ProxyRole) -> Result<User, DomainError> {
        let wanted = match role {
            ProxyRole::Admin => UserRole::Admin,
            ProxyRole::Member => UserRole::Member,
            ProxyRole::Unmanaged => return Ok(user),
        };
        if wanted == user.role {
            return Ok(user);
        }
        if self
            .users
            .update_role_keeping_an_admin(user.id, wanted)
            .await?
        {
            tracing::info!(
                "Trusted proxy changed the role of '{}' to {wanted}.",
                user.username
            );
            Ok(User {
                role: wanted,
                ..user
            })
        } else {
            tracing::warn!(
                "Trusted proxy asked to make '{}' a {wanted}, but it is the last administrator; the role is kept.",
                user.username
            );
            Ok(user)
        }
    }
}
