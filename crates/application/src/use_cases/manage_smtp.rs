use domain::{DomainError, SmtpConfig, SmtpConfigRepository, SmtpEncryption, SmtpTester};
use std::sync::Arc;

pub struct GetSmtpConfigUseCase {
    smtp_repo: Arc<dyn SmtpConfigRepository>,
}

impl GetSmtpConfigUseCase {
    pub fn new(smtp_repo: Arc<dyn SmtpConfigRepository>) -> Self {
        Self { smtp_repo }
    }

    pub async fn execute(&self) -> Result<Option<SmtpConfig>, DomainError> {
        self.smtp_repo.get_config().await
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmtpPasswordInput {
    KeepStored,
    Replace(String),
}

impl SmtpPasswordInput {
    pub fn from_submitted(raw: String) -> Self {
        if raw.is_empty() {
            Self::KeepStored
        } else {
            Self::Replace(raw)
        }
    }
}

#[derive(Debug, Clone)]
pub struct SaveSmtpConfigInput {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: SmtpPasswordInput,
    pub encryption: SmtpEncryption,
    pub sender_email: String,
    pub sender_name: Option<String>,
}

pub struct SaveSmtpConfigUseCase {
    smtp_repo: Arc<dyn SmtpConfigRepository>,
}

impl SaveSmtpConfigUseCase {
    pub fn new(smtp_repo: Arc<dyn SmtpConfigRepository>) -> Self {
        Self { smtp_repo }
    }

    pub async fn execute(
        &self,
        input: SaveSmtpConfigInput,
    ) -> Result<SmtpConfig, DomainError> {
        let config = self.resolve(input).await?;
        self.smtp_repo.save_config(&config).await?;
        Ok(config)
    }

    pub async fn resolve(&self, input: SaveSmtpConfigInput) -> Result<SmtpConfig, DomainError> {
        let stored = self.smtp_repo.get_config().await?;
        let password = match input.password {
            SmtpPasswordInput::Replace(password) => password,
            SmtpPasswordInput::KeepStored => stored
                .as_ref()
                .map(|existing| existing.password.clone())
                .ok_or_else(|| {
                    DomainError::ValidationError("An SMTP password is required".to_string())
                })?,
        };
        let mut config = SmtpConfig::new(
            input.host,
            input.port,
            input.username,
            password,
            input.encryption,
            input.sender_email,
            input.sender_name,
        )?;
        if let Some(existing) = stored {
            config.id = existing.id;
        }
        Ok(config)
    }
}

pub struct TestSmtpConnectionUseCase {
    smtp_repo: Arc<dyn SmtpConfigRepository>,
    smtp_tester: Arc<dyn SmtpTester>,
}

impl TestSmtpConnectionUseCase {
    pub fn new(
        smtp_repo: Arc<dyn SmtpConfigRepository>,
        smtp_tester: Arc<dyn SmtpTester>,
    ) -> Self {
        Self {
            smtp_repo,
            smtp_tester,
        }
    }

    pub async fn execute(
        &self,
        override_config: Option<SmtpConfig>,
        test_recipient: &str,
    ) -> Result<(), DomainError> {
        let config = match override_config {
            Some(cfg) => cfg,
            None => self
                .smtp_repo
                .get_config()
                .await?
                .ok_or_else(|| {
                    DomainError::ValidationError(
                        "Aucune configuration SMTP enregistrée à tester".to_string(),
                    )
                })?,
        };

        let trimmed_recipient = test_recipient.trim();
        if trimmed_recipient.len() < 5 || trimmed_recipient.len() > 254 {
            return Err(DomainError::ValidationError(
                "Test recipient email length must be between 5 and 254 characters".to_string(),
            ));
        }
        let at_pos = trimmed_recipient.find('@').ok_or_else(|| {
            DomainError::ValidationError("Test recipient email must contain '@'".to_string())
        })?;
        if !trimmed_recipient[at_pos..].contains('.') {
            return Err(DomainError::ValidationError(
                "Test recipient email domain must contain a '.'".to_string(),
            ));
        }

        self.smtp_tester.test_connection(&config, trimmed_recipient).await
    }
}
