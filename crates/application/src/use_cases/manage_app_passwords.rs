use chrono::{Duration, Utc};
use domain::{
    AppPassword, AppPasswordGenerator, AppPasswordRepository, AppPasswordSecret, DomainError, User,
    UserRepository, APP_PASSWORDS_PER_USER,
};
use std::sync::Arc;
use uuid::Uuid;

const LAST_USE_RESOLUTION_MINUTES: i64 = 5;

pub struct IssuedAppPassword {
    pub app_password: AppPassword,
    pub secret: AppPasswordSecret,
}

pub struct ManageAppPasswordsUseCase {
    app_passwords: Arc<dyn AppPasswordRepository>,
    users: Arc<dyn UserRepository>,
    generator: Arc<dyn AppPasswordGenerator>,
}

impl ManageAppPasswordsUseCase {
    pub fn new(
        app_passwords: Arc<dyn AppPasswordRepository>,
        users: Arc<dyn UserRepository>,
        generator: Arc<dyn AppPasswordGenerator>,
    ) -> Self {
        Self {
            app_passwords,
            users,
            generator,
        }
    }

    pub async fn list(&self, owner: &User) -> Result<Vec<AppPassword>, DomainError> {
        self.app_passwords.list_for_user(owner.id).await
    }

    pub async fn create(
        &self,
        owner: &User,
        label: &str,
    ) -> Result<IssuedAppPassword, DomainError> {
        let secret = self.generator.generate();
        let app_password = AppPassword::new(
            owner.id,
            label,
            self.generator.digest(&secret),
            self.generator.koreader_key_digests(&secret),
        )?;
        if !self
            .app_passwords
            .insert_within_limit(&app_password, APP_PASSWORDS_PER_USER)
            .await?
        {
            return Err(DomainError::Conflict(format!(
                "An account holds at most {APP_PASSWORDS_PER_USER} app passwords"
            )));
        }
        Ok(IssuedAppPassword {
            app_password,
            secret,
        })
    }

    pub async fn revoke(&self, owner: &User, id: Uuid) -> Result<(), DomainError> {
        if self.app_passwords.delete_for_user(owner.id, id).await? {
            Ok(())
        } else {
            Err(DomainError::NotFound(format!("App password {id}")))
        }
    }

    pub async fn authenticate(
        &self,
        username: &str,
        presented: &str,
    ) -> Result<Option<User>, DomainError> {
        let Some(secret) = AppPasswordSecret::parse(presented) else {
            return Ok(None);
        };
        let digest = self.generator.digest(&secret);
        let app_password = self.app_passwords.find_by_hash(&digest).await?;
        self.owner_of(app_password, username).await
    }

    pub async fn authenticate_koreader(
        &self,
        username: &str,
        koreader_key: &str,
    ) -> Result<Option<User>, DomainError> {
        let digest = self.generator.koreader_key_digest(koreader_key);
        let app_password = self.app_passwords.find_by_koreader_key(&digest).await?;
        self.owner_of(app_password, username).await
    }

    async fn owner_of(
        &self,
        app_password: Option<AppPassword>,
        username: &str,
    ) -> Result<Option<User>, DomainError> {
        let Some(app_password) = app_password else {
            return Ok(None);
        };
        let Some(user) = self.users.get_by_id(app_password.user_id).await? else {
            return Ok(None);
        };
        if user.username != username.trim() {
            return Ok(None);
        }
        let now = Utc::now();
        self.app_passwords
            .record_use(
                app_password.id,
                now,
                now - Duration::minutes(LAST_USE_RESOLUTION_MINUTES),
            )
            .await?;
        Ok(Some(user))
    }
}
