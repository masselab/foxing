mod graphql;
mod oauth;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use domain::{
    DeviceAuthorization, DomainError, HardcoverEdition, HardcoverGateway, HardcoverProfile,
    HardcoverTokens, LibraryEntry,
};
use graphql::GraphqlClient;
use oauth::HardcoverOauth;
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;

pub const DEFAULT_HARDCOVER_API_URL: &str = "https://api.hardcover.app";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const USER_AGENT: &str = concat!(
    "Foxing/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/masselab/foxing)"
);

#[derive(Debug, Clone)]
pub struct HardcoverConfig {
    pub client_id: String,
    pub api_url: String,
}

pub struct HttpHardcoverGateway {
    oauth: HardcoverOauth,
    graphql: GraphqlClient,
}

pub(crate) fn upstream_error(context: &str, error: impl std::fmt::Display) -> DomainError {
    DomainError::DeliveryError(format!("Hardcover {context}: {error}"))
}

impl HttpHardcoverGateway {
    pub fn new(config: &HardcoverConfig) -> Result<Self, DomainError> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| upstream_error("client", e))?;
        let api_url = config.api_url.trim_end_matches('/');
        Ok(Self {
            oauth: HardcoverOauth::new(http.clone(), &config.client_id, api_url)?,
            graphql: GraphqlClient::new(http, format!("{api_url}/v1/graphql")),
        })
    }
}

#[derive(Deserialize)]
struct Identified {
    id: i64,
}

#[derive(Deserialize)]
struct MeData {
    me: Vec<ProfileRow>,
}

#[derive(Deserialize)]
struct ProfileRow {
    id: i64,
    username: String,
}

#[derive(Deserialize)]
struct EditionsData {
    editions: Vec<EditionRow>,
}

#[derive(Deserialize)]
struct EditionRow {
    id: i64,
    book_id: i64,
}

#[derive(Deserialize)]
struct UserBooksData {
    user_books: Vec<Identified>,
}

#[derive(Deserialize)]
struct LibraryData {
    user_books: Vec<LibraryRow>,
}

#[derive(Deserialize)]
struct LibraryRow {
    id: i64,
    book_id: i64,
    edition_id: Option<i64>,
    status_id: i64,
    updated_at: DateTime<Utc>,
    book: LibraryBook,
}

#[derive(Deserialize)]
struct LibraryBook {
    editions: Vec<IsbnRow>,
}

#[derive(Deserialize)]
struct IsbnRow {
    isbn_13: Option<String>,
}

const LIBRARY_CHANGES: &str = "query LibraryChanges($user: Int!, $since: timestamptz!, $isbns: [String!]!, $limit: Int!) { \
user_books(where: {user_id: {_eq: $user}, updated_at: {_gt: $since}, book: {editions: {isbn_13: {_in: $isbns}}}}, \
order_by: [{updated_at: asc}, {id: asc}], limit: $limit) { \
id book_id edition_id status_id updated_at book { editions(where: {isbn_13: {_in: $isbns}}) { isbn_13 } } } }";

#[derive(Deserialize)]
struct UserBookChange {
    id: Option<i64>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct InsertData {
    insert_user_book: Option<UserBookChange>,
}

#[derive(Deserialize)]
struct UpdateData {
    update_user_book: Option<UserBookChange>,
}

fn changed_id(change: Option<UserBookChange>, action: &str) -> Result<i64, DomainError> {
    match change {
        Some(UserBookChange {
            id: Some(id),
            error: None,
        }) => Ok(id),
        Some(UserBookChange {
            error: Some(error), ..
        }) => Err(upstream_error(action, error)),
        _ => Err(DomainError::NotFound(format!(
            "Hardcover {action}: the library entry is gone"
        ))),
    }
}

#[async_trait]
impl HardcoverGateway for HttpHardcoverGateway {
    async fn begin_device_authorization(&self) -> Result<DeviceAuthorization, DomainError> {
        self.oauth.begin_device_authorization().await
    }

    async fn await_device_tokens(
        &self,
        authorization: &DeviceAuthorization,
    ) -> Result<HardcoverTokens, DomainError> {
        self.oauth.await_device_tokens(authorization).await
    }

    async fn refresh(&self, tokens: &HardcoverTokens) -> Result<HardcoverTokens, DomainError> {
        self.oauth.refresh(tokens).await
    }

    async fn revoke(&self, tokens: &HardcoverTokens) -> Result<(), DomainError> {
        self.oauth.revoke(tokens).await
    }

    async fn profile(&self, access_token: &str) -> Result<HardcoverProfile, DomainError> {
        let data: MeData = self
            .graphql
            .run(
                access_token,
                "Me",
                "query Me { me { id username } }",
                json!({}),
            )
            .await?;
        data.me
            .into_iter()
            .next()
            .map(|row| HardcoverProfile {
                id: row.id,
                username: row.username,
            })
            .ok_or_else(|| upstream_error("profile", "no account for this token"))
    }

    async fn edition_by_isbn(
        &self,
        access_token: &str,
        isbn: &str,
    ) -> Result<Option<HardcoverEdition>, DomainError> {
        let data: EditionsData = self
            .graphql
            .run(
                access_token,
                "EditionByIsbn",
                "query EditionByIsbn($isbn: String!) { editions(where: {isbn_13: {_eq: $isbn}}, limit: 1) { id book_id } }",
                json!({ "isbn": isbn }),
            )
            .await?;
        Ok(data
            .editions
            .into_iter()
            .next()
            .map(|row| HardcoverEdition {
                book_id: row.book_id,
                edition_id: row.id,
            }))
    }

    async fn library_entry(
        &self,
        access_token: &str,
        user_id: i64,
        book_id: i64,
    ) -> Result<Option<i64>, DomainError> {
        let data: UserBooksData = self
            .graphql
            .run(
                access_token,
                "LibraryEntry",
                "query LibraryEntry($user: Int!, $book: Int!) { user_books(where: {user_id: {_eq: $user}, book_id: {_eq: $book}}, limit: 1) { id } }",
                json!({ "user": user_id, "book": book_id }),
            )
            .await?;
        Ok(data.user_books.into_iter().next().map(|row| row.id))
    }

    async fn add_to_library(
        &self,
        access_token: &str,
        edition: &HardcoverEdition,
        status_id: i64,
    ) -> Result<i64, DomainError> {
        let data: InsertData = self
            .graphql
            .run(
                access_token,
                "AddToLibrary",
                "mutation AddToLibrary($book: Int!, $edition: Int!, $status: Int!) { insert_user_book(object: {book_id: $book, edition_id: $edition, status_id: $status}) { id error } }",
                json!({ "book": edition.book_id, "edition": edition.edition_id, "status": status_id }),
            )
            .await?;
        changed_id(data.insert_user_book, "library insert")
    }

    async fn set_status(
        &self,
        access_token: &str,
        user_book_id: i64,
        status_id: i64,
    ) -> Result<(), DomainError> {
        let data: UpdateData = self
            .graphql
            .run(
                access_token,
                "SetStatus",
                "mutation SetStatus($id: Int!, $status: Int!) { update_user_book(id: $id, object: {status_id: $status}) { id error } }",
                json!({ "id": user_book_id, "status": status_id }),
            )
            .await?;
        changed_id(data.update_user_book, "status update").map(|_| ())
    }

    async fn library_changes(
        &self,
        access_token: &str,
        user_id: i64,
        since: Option<DateTime<Utc>>,
        isbns: &[String],
        limit: usize,
    ) -> Result<Vec<LibraryEntry>, DomainError> {
        let since = since.unwrap_or(DateTime::UNIX_EPOCH);
        let data: LibraryData = self
            .graphql
            .run(
                access_token,
                "LibraryChanges",
                LIBRARY_CHANGES,
                json!({ "user": user_id, "since": since.to_rfc3339(), "isbns": isbns, "limit": limit }),
            )
            .await?;
        Ok(data
            .user_books
            .into_iter()
            .map(|row| LibraryEntry {
                user_book_id: row.id,
                book_id: row.book_id,
                edition_id: row.edition_id,
                status_id: row.status_id,
                updated_at: row.updated_at,
                isbns: row
                    .book
                    .editions
                    .into_iter()
                    .filter_map(|edition| edition.isbn_13)
                    .collect(),
            })
            .collect())
    }
}
