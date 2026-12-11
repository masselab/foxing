use crate::use_cases::create_user::validate_password;
use crate::use_cases::{AuthenticateUserUseCase, CreateUserUseCase};
use domain::{
    AppPasswordRepository, DomainError, PasswordHasher, SessionRepository, SessionToken,
    SessionTokenService, User, UserRepository, UserRole,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct ManageUsersUseCase {
    users: Arc<dyn UserRepository>,
    sessions: Arc<dyn SessionRepository>,
    app_passwords: Arc<dyn AppPasswordRepository>,
    password_hasher: Arc<dyn PasswordHasher>,
    create_user: Arc<CreateUserUseCase>,
}

impl ManageUsersUseCase {
    pub fn new(
        users: Arc<dyn UserRepository>,
        sessions: Arc<dyn SessionRepository>,
        app_passwords: Arc<dyn AppPasswordRepository>,
        password_hasher: Arc<dyn PasswordHasher>,
        create_user: Arc<CreateUserUseCase>,
    ) -> Self {
        Self {
            users,
            sessions,
            app_passwords,
            password_hasher,
            create_user,
        }
    }

    pub async fn list(&self) -> Result<Vec<User>, DomainError> {
        self.users.list_all().await
    }

    pub async fn create(
        &self,
        username: String,
        password: String,
        role: UserRole,
    ) -> Result<User, DomainError> {
        self.create_user.execute(username, password, role).await
    }

    pub async fn change_role(
        &self,
        actor: &User,
        target: Uuid,
        role: UserRole,
    ) -> Result<User, DomainError> {
        let user = self.other_account(actor, target).await?;
        if user.role == role {
            return Ok(user);
        }
        if !self
            .users
            .update_role_keeping_an_admin(target, role)
            .await?
        {
            return Err(self.refusal_for(target).await?);
        }
        Ok(User { role, ..user })
    }

    pub async fn reset_password(
        &self,
        actor: &User,
        target: Uuid,
        password: &str,
    ) -> Result<(), DomainError> {
        validate_password(password)?;
        self.other_account(actor, target).await?;
        let password_hash = self.password_hasher.hash_password(password).await?;
        if !self
            .users
            .update_password_hash(target, &password_hash)
            .await?
        {
            return Err(account_not_found(target));
        }
        self.sessions.delete_for_user(target, None).await?;
        self.app_passwords.delete_all_for_user(target).await?;
        Ok(())
    }

    pub async fn delete(&self, actor: &User, target: Uuid) -> Result<(), DomainError> {
        self.other_account(actor, target).await?;
        if !self.users.delete_keeping_an_admin(target).await? {
            return Err(self.refusal_for(target).await?);
        }
        Ok(())
    }

    async fn other_account(&self, actor: &User, target: Uuid) -> Result<User, DomainError> {
        if actor.id == target {
            return Err(DomainError::AuthorizationError(
                "Manage your own account from the account page".to_string(),
            ));
        }
        self.users
            .get_by_id(target)
            .await?
            .ok_or_else(|| account_not_found(target))
    }

    async fn refusal_for(&self, target: Uuid) -> Result<DomainError, DomainError> {
        Ok(match self.users.get_by_id(target).await? {
            Some(_) => DomainError::Conflict("The last administrator must stay".to_string()),
            None => account_not_found(target),
        })
    }
}

fn account_not_found(id: Uuid) -> DomainError {
    DomainError::NotFound(format!("User '{id}' not found"))
}

pub struct ChangeOwnPasswordUseCase {
    authenticate: Arc<AuthenticateUserUseCase>,
    users: Arc<dyn UserRepository>,
    password_hasher: Arc<dyn PasswordHasher>,
    sessions: Arc<dyn SessionRepository>,
    tokens: Arc<dyn SessionTokenService>,
}

impl ChangeOwnPasswordUseCase {
    pub fn new(
        authenticate: Arc<AuthenticateUserUseCase>,
        users: Arc<dyn UserRepository>,
        password_hasher: Arc<dyn PasswordHasher>,
        sessions: Arc<dyn SessionRepository>,
        tokens: Arc<dyn SessionTokenService>,
    ) -> Self {
        Self {
            authenticate,
            users,
            password_hasher,
            sessions,
            tokens,
        }
    }

    pub async fn execute(
        &self,
        user: &User,
        current_password: &str,
        new_password: &str,
        current_session_token: Option<&str>,
    ) -> Result<(), DomainError> {
        validate_password(new_password)?;
        self.authenticate
            .execute(&user.username, current_password)
            .await?;
        let password_hash = self.password_hasher.hash_password(new_password).await?;
        if !self
            .users
            .update_password_hash(user.id, &password_hash)
            .await?
        {
            return Err(account_not_found(user.id));
        }
        let kept_session = current_session_token
            .and_then(|raw| SessionToken::new(raw).ok())
            .map(|token| self.tokens.digest(&token));
        self.sessions
            .delete_for_user(user.id, kept_session.as_deref())
            .await?;
        Ok(())
    }
}
