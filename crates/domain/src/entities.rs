use crate::classification::{SeriesEntry, Tag};
use crate::contributors::{byline, Contributor};
use crate::email::EmailAddress;
use crate::errors::DomainError;
use crate::invalid_input::{InputField, InputProblem, InvalidInput};
use crate::publication::{LanguageCode, Publication};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

fn invalid(field: InputField, problem: InputProblem) -> DomainError {
    DomainError::InvalidInput(InvalidInput::new(field, problem))
}

fn reject_control_characters(field: InputField, value: &str) -> Result<(), DomainError> {
    if value.chars().any(char::is_control) {
        return Err(invalid(field, InputProblem::ControlCharacters));
    }
    Ok(())
}

pub const MAX_BOOK_TITLE_CHARS: usize = 512;
pub const MAX_AUTHOR_BYLINE_CHARS: usize = 1024;
pub const MAX_BOOK_DESCRIPTION_CHARS: usize = 64 * 1024;
pub const MAX_DEVICE_NAME_CHARS: usize = 100;

pub fn longer_than_limit(field: &str, max_chars: usize) -> DomainError {
    DomainError::ValidationError(format!("{field} is longer than {max_chars} characters"))
}

fn reject_longer_than(field: InputField, value: &str, max_chars: usize) -> Result<(), DomainError> {
    if value.chars().nth(max_chars).is_some() {
        return Err(invalid(field, InputProblem::TooLong { max_chars }));
    }
    Ok(())
}

pub fn normalized_description(description: Option<String>) -> Result<Option<String>, DomainError> {
    let description = description
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty());
    let has_forbidden_control = description.as_deref().is_some_and(|text| {
        text.chars()
            .any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
    });
    if has_forbidden_control {
        return Err(invalid(
            InputField::BookDescription,
            InputProblem::ControlCharacters,
        ));
    }
    if let Some(text) = description.as_deref() {
        reject_longer_than(
            InputField::BookDescription,
            text,
            MAX_BOOK_DESCRIPTION_CHARS,
        )?;
    }
    Ok(description)
}

pub fn validated_title(title: &str) -> Result<String, DomainError> {
    let trimmed_title = title.trim();
    if trimmed_title.is_empty() {
        return Err(invalid(InputField::BookTitle, InputProblem::Empty));
    }
    reject_control_characters(InputField::BookTitle, trimmed_title)?;
    reject_longer_than(InputField::BookTitle, trimmed_title, MAX_BOOK_TITLE_CHARS)?;
    Ok(trimmed_title.to_string())
}

pub fn validated_author_name(name: &str) -> Result<String, DomainError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(invalid(InputField::Author, InputProblem::Empty));
    }
    reject_control_characters(InputField::Author, trimmed)?;
    reject_longer_than(InputField::Author, trimmed, MAX_AUTHOR_BYLINE_CHARS)?;
    Ok(trimmed.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    pub id: Uuid,
    pub title: String,
    #[serde(default)]
    pub title_sort: String,
    pub contributors: Vec<Contributor>,
    #[serde(default)]
    pub series: Option<SeriesEntry>,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub publication: Publication,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub created_at: DateTime<Utc>,
}

fn require_contributors(contributors: &[Contributor]) -> Result<(), DomainError> {
    if contributors.is_empty() {
        return Err(invalid(InputField::Author, InputProblem::Empty));
    }
    Ok(())
}

impl Book {
    pub fn new(
        title: impl Into<String>,
        contributors: Vec<Contributor>,
        description: Option<String>,
        cover_path: Option<String>,
    ) -> Result<Self, DomainError> {
        require_contributors(&contributors)?;
        let title = validated_title(&title.into())?;
        Ok(Self {
            id: Uuid::new_v4(),
            title_sort: title.clone(),
            title,
            contributors,
            series: None,
            tags: Vec::new(),
            publication: Publication::default(),
            description: normalized_description(description)?,
            cover_path: cover_path
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty()),
            created_at: Utc::now(),
        })
    }

    pub fn update_metadata(
        &mut self,
        title: impl Into<String>,
        description: Option<String>,
    ) -> Result<(), DomainError> {
        let title = validated_title(&title.into())?;
        let description = normalized_description(description)?;
        if self.title_sort == self.title {
            self.title_sort = title.clone();
        }
        self.title = title;
        self.description = description;
        Ok(())
    }

    pub fn sort_title_as(&mut self, title_sort: Option<&str>) -> Result<(), DomainError> {
        self.title_sort = match title_sort.filter(|sort| !sort.trim().is_empty()) {
            Some(sort) => validated_title(sort)?,
            None => self.title.clone(),
        };
        Ok(())
    }

    pub fn replace_contributors(
        &mut self,
        contributors: Vec<Contributor>,
    ) -> Result<(), DomainError> {
        require_contributors(&contributors)?;
        self.contributors = contributors;
        Ok(())
    }

    pub fn byline(&self) -> String {
        byline(&self.contributors)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BookFormat {
    Epub,
    Pdf,
}

impl BookFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            BookFormat::Epub => "epub",
            BookFormat::Pdf => "pdf",
        }
    }

    pub fn from_extension(ext: &str) -> Result<Self, DomainError> {
        match ext.trim().to_lowercase().as_str() {
            "epub" => Ok(BookFormat::Epub),
            "pdf" => Ok(BookFormat::Pdf),
            other => Err(DomainError::UnsupportedFormat(other.to_string())),
        }
    }
}

impl std::fmt::Display for BookFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BookFormat::Epub => write!(f, "EPUB"),
            BookFormat::Pdf => write!(f, "PDF"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookFile {
    pub id: Uuid,
    pub book_id: Uuid,
    pub format: BookFormat,
    pub file_path: String,
    pub size_bytes: u64,
}

impl BookFile {
    pub fn new(
        book_id: Uuid,
        format: BookFormat,
        file_path: impl Into<String>,
        size_bytes: u64,
    ) -> Result<Self, DomainError> {
        let file_path = file_path.into();
        let trimmed_path = file_path.trim();
        if trimmed_path.is_empty() {
            return Err(DomainError::ValidationError(
                "Book file path cannot be empty".to_string(),
            ));
        }
        if size_bytes == 0 {
            return Err(DomainError::ValidationError(
                "Book file size must be greater than zero bytes".to_string(),
            ));
        }

        Ok(Self {
            id: Uuid::new_v4(),
            book_id,
            format,
            file_path: trimmed_path.to_string(),
            size_bytes,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookSummary {
    pub id: Uuid,
    pub title: String,
    pub contributors: Vec<Contributor>,
    #[serde(default)]
    pub series: Option<SeriesEntry>,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub publication: Publication,
    pub description: Option<String>,
    pub cover_path: Option<String>,
    pub formats: Vec<BookFormat>,
    pub file_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl BookSummary {
    pub fn byline(&self) -> String {
        byline(&self.contributors)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageAnchor {
    After(Uuid),
    Before(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    page: u32,
    per_page: u32,
    anchor: Option<PageAnchor>,
}

impl PageRequest {
    pub const MAX_PER_PAGE: u32 = 200;

    pub fn new(page: u32, per_page: u32) -> Result<Self, DomainError> {
        if page == 0 {
            return Err(DomainError::ValidationError(
                "Page numbers start at 1".to_string(),
            ));
        }
        if per_page == 0 || per_page > Self::MAX_PER_PAGE {
            return Err(DomainError::ValidationError(format!(
                "Page size must be between 1 and {}",
                Self::MAX_PER_PAGE
            )));
        }
        Ok(Self {
            page,
            per_page,
            anchor: None,
        })
    }

    pub fn anchored(page: u32, per_page: u32, anchor: PageAnchor) -> Result<Self, DomainError> {
        if page == 1 {
            return Err(DomainError::ValidationError(
                "The first page starts at the beginning of the list".to_string(),
            ));
        }
        Ok(Self {
            anchor: Some(anchor),
            ..Self::new(page, per_page)?
        })
    }

    pub fn anchor(&self) -> Option<PageAnchor> {
        self.anchor
    }

    pub fn page(&self) -> u32 {
        self.page
    }

    pub fn per_page(&self) -> u32 {
        self.per_page
    }

    pub fn offset(&self) -> u64 {
        u64::from(self.page - 1) * u64::from(self.per_page)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookPage {
    pub items: Vec<BookSummary>,
    pub total: u64,
    pub page: u32,
    pub per_page: u32,
}

pub fn page_count(total: u64, per_page: u32) -> u32 {
    let pages = total.div_ceil(u64::from(per_page.max(1)));
    u32::try_from(pages.max(1)).unwrap_or(u32::MAX)
}

impl BookPage {
    pub fn page_count(&self) -> u32 {
        page_count(self.total, self.per_page)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BookFilter {
    pub text: Option<String>,
    pub format: Option<BookFormat>,
    pub author: Option<String>,
    pub series: Option<String>,
    pub tag: Option<String>,
    pub language: Option<LanguageCode>,
    pub publisher: Option<String>,
    pub shelf: Option<Uuid>,
}

impl BookFilter {
    pub fn text(query: Option<&str>) -> Self {
        Self {
            text: query.map(str::to_string),
            ..Self::default()
        }
    }

    pub fn ensure_sortable_by(&self, sort: BookSortOrder) -> Result<(), DomainError> {
        let has_series = self
            .series
            .as_deref()
            .is_some_and(|series| !series.trim().is_empty());
        if sort == BookSortOrder::SeriesIndex && !has_series {
            return Err(DomainError::ValidationError(
                "Sorting by series number needs a series filter".to_string(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BookSortOrder {
    #[default]
    Recent,
    TitleAsc,
    TitleDesc,
    AuthorAsc,
    SeriesIndex,
}

impl BookSortOrder {
    pub fn from_str_opt(s: &str) -> Result<Self, DomainError> {
        match s.trim().to_lowercase().as_str() {
            "recent" | "date" | "latest" => Ok(Self::Recent),
            "title" | "title_asc" => Ok(Self::TitleAsc),
            "title_desc" => Ok(Self::TitleDesc),
            "author" | "author_asc" => Ok(Self::AuthorAsc),
            "series" => Ok(Self::SeriesIndex),
            other => Err(DomainError::ValidationError(format!(
                "Invalid sort order: {other}"
            ))),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::TitleAsc => "title_asc",
            Self::TitleDesc => "title_desc",
            Self::AuthorAsc => "author_asc",
            Self::SeriesIndex => "series",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpubChapter {
    pub page_index: usize,
    pub total_pages: usize,
    pub title: Option<String>,
    pub html_content: String,
    #[serde(default)]
    pub chapter_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompressionSummary {
    pub file_id: Uuid,
    pub original_size_bytes: u64,
    pub compressed_size_bytes: u64,
    pub bytes_saved: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    Admin,
    Member,
}

impl std::fmt::Display for UserRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Admin => write!(f, "admin"),
            Self::Member => write!(f, "member"),
        }
    }
}

impl std::str::FromStr for UserRole {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "admin" => Ok(Self::Admin),
            "member" => Ok(Self::Member),
            other => Err(DomainError::ValidationError(format!(
                "Invalid user role: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: Uuid,
    pub username: String,
    pub password_hash: String,
    pub role: UserRole,
    pub created_at: DateTime<Utc>,
}

impl User {
    pub fn new(
        username: impl Into<String>,
        password_hash: impl Into<String>,
        role: UserRole,
    ) -> Result<Self, DomainError> {
        let username = username.into();
        let trimmed_name = username.trim();
        if trimmed_name.len() < 3 || trimmed_name.len() > 50 {
            return Err(DomainError::ValidationError(
                "Username must be between 3 and 50 characters".to_string(),
            ));
        }
        if !trimmed_name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
        {
            return Err(DomainError::ValidationError(
                "Username can only contain alphanumeric characters, underscores, and dashes"
                    .to_string(),
            ));
        }

        let password_hash = password_hash.into();
        let trimmed_hash = password_hash.trim();
        if trimmed_hash.is_empty() {
            return Err(DomainError::ValidationError(
                "Password hash cannot be empty".to_string(),
            ));
        }

        Ok(Self {
            id: Uuid::new_v4(),
            username: trimmed_name.to_string(),
            password_hash: trimmed_hash.to_string(),
            role,
            created_at: Utc::now(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPublicProfile {
    pub id: Uuid,
    pub username: String,
    pub role: UserRole,
    pub created_at: DateTime<Utc>,
}

impl From<&User> for UserPublicProfile {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            username: user.username.clone(),
            role: user.role,
            created_at: user.created_at,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceKind {
    Kindle,
    Kobo,
    Generic,
}

impl DeviceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            DeviceKind::Kindle => "kindle",
            DeviceKind::Kobo => "kobo",
            DeviceKind::Generic => "generic",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DomainError> {
        match raw.trim().to_lowercase().as_str() {
            "kindle" => Ok(DeviceKind::Kindle),
            "kobo" => Ok(DeviceKind::Kobo),
            "generic" => Ok(DeviceKind::Generic),
            _ => Err(DomainError::ValidationError(format!(
                "Unknown device kind '{raw}': expected kindle, kobo or generic"
            ))),
        }
    }
}

impl std::fmt::Display for DeviceKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeviceKind::Kindle => write!(f, "Kindle"),
            DeviceKind::Kobo => write!(f, "Kobo"),
            DeviceKind::Generic => write!(f, "Générique"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: Uuid,
    pub name: String,
    pub email: EmailAddress,
    pub kind: DeviceKind,
    pub created_at: DateTime<Utc>,
}

impl Device {
    pub fn new(
        name: impl Into<String>,
        email: impl Into<String>,
        kind: DeviceKind,
    ) -> Result<Self, DomainError> {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return Err(invalid(InputField::DeviceName, InputProblem::Empty));
        }
        reject_longer_than(InputField::DeviceName, &name, MAX_DEVICE_NAME_CHARS)?;

        let email = EmailAddress::parse(&email.into())?;

        Ok(Self {
            id: Uuid::new_v4(),
            name,
            email,
            kind,
            created_at: Utc::now(),
        })
    }
}

pub const DEFAULT_SMTP_CONFIG_ID: &str = "00000000-0000-0000-0000-000000000001";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmtpEncryption {
    StartTls,
    Tls,
    None,
}

impl std::str::FromStr for SmtpEncryption {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "starttls" => Ok(SmtpEncryption::StartTls),
            "tls" | "ssl" | "ssl/tls" => Ok(SmtpEncryption::Tls),
            "none" | "plain" => Ok(SmtpEncryption::None),
            _ => Err(DomainError::ValidationError(format!(
                "Invalid SMTP encryption: '{s}'. Expected 'starttls', 'tls', or 'none'"
            ))),
        }
    }
}

impl std::fmt::Display for SmtpEncryption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SmtpEncryption::StartTls => write!(f, "STARTTLS"),
            SmtpEncryption::Tls => write!(f, "TLS"),
            SmtpEncryption::None => write!(f, "None"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmtpConfig {
    pub id: Uuid,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub encryption: SmtpEncryption,
    pub sender_email: EmailAddress,
    pub sender_name: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl SmtpConfig {
    pub fn new(
        host: impl Into<String>,
        port: u16,
        username: impl Into<String>,
        password: impl Into<String>,
        encryption: SmtpEncryption,
        sender_email: impl Into<String>,
        sender_name: Option<String>,
    ) -> Result<Self, DomainError> {
        let host = host.into().trim().to_string();
        if host.is_empty() {
            return Err(invalid(InputField::SmtpHost, InputProblem::Empty));
        }

        if port == 0 {
            return Err(invalid(
                InputField::SmtpPort,
                InputProblem::Malformed {
                    reason: "the port cannot be 0",
                },
            ));
        }

        let username = username.into().trim().to_string();
        if username.is_empty() {
            return Err(invalid(InputField::SmtpUsername, InputProblem::Empty));
        }

        let password = password.into().trim().to_string();
        if password.is_empty() {
            return Err(invalid(InputField::SmtpPassword, InputProblem::Empty));
        }

        let sender_email =
            EmailAddress::parse(&sender_email.into()).map_err(|error| match error {
                DomainError::InvalidInput(problem) => {
                    DomainError::InvalidInput(problem.for_field(InputField::SenderEmail))
                }
                other => other,
            })?;

        let sender_name = sender_name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty());

        let id = Uuid::parse_str(DEFAULT_SMTP_CONFIG_ID)
            .map_err(|e| DomainError::ValidationError(e.to_string()))?;

        Ok(Self {
            id,
            host,
            port,
            username,
            password,
            encryption,
            sender_email,
            sender_name,
            updated_at: Utc::now(),
        })
    }
}
