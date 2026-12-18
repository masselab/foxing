mod bounded_http;
mod cover_image;
mod google_books;
mod open_library;

pub use bounded_http::{BoundedHttp, OnlineLookupLimits};
pub use cover_image::validated_cover;
pub use google_books::GoogleBooks;
pub use open_library::OpenLibrary;

use domain::{DomainError, LanguageCode, MetadataProvider};
pub use reqwest::Url;
use std::sync::Arc;

pub const OPEN_LIBRARY_URL: &str = "https://openlibrary.org";
pub const OPEN_LIBRARY_COVERS_URL: &str = "https://covers.openlibrary.org";
pub const GOOGLE_BOOKS_URL: &str = "https://www.googleapis.com";
pub const GOOGLE_BOOKS_COVERS_URL: &str = "https://books.google.com";

#[derive(Clone)]
pub struct ApiKey(String);

impl ApiKey {
    pub fn new(raw: &str) -> Option<Self> {
        let key = raw.trim();
        (!key.is_empty()).then(|| Self(key.to_string()))
    }

    fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ApiKey(..)")
    }
}

#[derive(Clone, Debug)]
pub struct OnlineMetadataServices {
    pub open_library: Url,
    pub open_library_covers: Url,
    pub google_books: Url,
    pub google_books_covers: Url,
    pub google_books_api_key: Option<ApiKey>,
}

impl Default for OnlineMetadataServices {
    fn default() -> Self {
        let parse = |raw| Url::parse(raw).expect("built-in service URLs parse");
        Self {
            open_library: parse(OPEN_LIBRARY_URL),
            open_library_covers: parse(OPEN_LIBRARY_COVERS_URL),
            google_books: parse(GOOGLE_BOOKS_URL),
            google_books_covers: parse(GOOGLE_BOOKS_COVERS_URL),
            google_books_api_key: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct OnlineMetadataConfig {
    http: BoundedHttp,
    services: OnlineMetadataServices,
}

impl OnlineMetadataConfig {
    pub fn new(
        services: OnlineMetadataServices,
        limits: OnlineLookupLimits,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            http: BoundedHttp::new(limits)?,
            services,
        })
    }

    pub fn providers(&self) -> Vec<Arc<dyn MetadataProvider>> {
        let services = &self.services;
        vec![
            Arc::new(OpenLibrary::new(
                self.http.clone(),
                services.open_library.clone(),
                services.open_library_covers.clone(),
            )),
            Arc::new(GoogleBooks::new(
                self.http.clone(),
                services.google_books.clone(),
                services.google_books_covers.clone(),
                services.google_books_api_key.clone(),
            )),
        ]
    }
}

pub fn service_url(variable: &str, raw: &str) -> Result<Url, DomainError> {
    let url = Url::parse(raw.trim()).map_err(|error| {
        DomainError::ValidationError(format!("{variable} must be an http(s) URL: {error}"))
    })?;
    if !matches!(url.scheme(), "http" | "https") || url.cannot_be_a_base() {
        return Err(DomainError::ValidationError(format!(
            "{variable} must be an http(s) URL, got '{raw}'"
        )));
    }
    Ok(url)
}

fn endpoint(base: &Url, path: &str) -> Url {
    let mut url = base.clone();
    let joined = format!("{}/{}", base.path().trim_end_matches('/'), path);
    url.set_path(&joined);
    url
}

fn language_tags<'a>(codes: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for code in codes {
        if let Ok(language) = LanguageCode::parse(code) {
            let tag = language.tag().to_string();
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
    }
    tags
}

fn isbn_13_first<'a>(candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut fallback = None;
    for raw in candidates {
        let digits: String = raw.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
        if digits.len() == 13 {
            return Some(digits);
        }
        if fallback.is_none() && digits.len() == 10 {
            fallback = Some(digits);
        }
    }
    fallback
}

fn non_blank(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}
