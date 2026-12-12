use crate::components::catalog_nav::{CatalogScope, PagerState};
use crate::components::language_switch::return_target;
use crate::components::OpdsPortalPage;
use crate::error::AppError;
use crate::extract::Checked;
use crate::public_origin::PublicOrigin;
use crate::routes::paging::{page_request, stale_anchor_redirect};
use crate::security::CurrentUser;
use crate::state::AppState;
use application::{OpdsFeedType, OPDS_PAGE_SIZE};
use axum::extract::{Path, Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, VARY};
use axum::http::{HeaderMap, HeaderValue, Uri};
use axum::response::{Html, IntoResponse, Response};
use axum::Extension;
use domain::{BookFilter, DomainError, IndexKind, PageRequest, INDEX_PAGE_SIZE};
use leptos::prelude::*;
use serde::Deserialize;
use uuid::Uuid;

const OPDS_MIME_TYPE: &str = "application/atom+xml;profile=opds-catalog;charset=utf-8";

const HTML_MEDIA_TYPES: [&str; 2] = ["text/html", "application/xhtml+xml"];
const FEED_MEDIA_TYPES: [&str; 3] = ["application/atom+xml", "application/xml", "text/xml"];

struct MediaPreference {
    quality_per_mille: u16,
    position: usize,
}

fn best_preference(accept: &str, media_types: &[&str]) -> Option<MediaPreference> {
    accept
        .split(',')
        .enumerate()
        .filter_map(|(position, range)| {
            let mut parts = range.split(';').map(str::trim);
            let media_type = parts.next()?.to_ascii_lowercase();
            if !media_types.contains(&media_type.as_str()) {
                return None;
            }
            let quality = parts
                .filter_map(|param| param.strip_prefix("q="))
                .find_map(|raw| raw.trim().parse::<f32>().ok())
                .unwrap_or(1.0)
                .clamp(0.0, 1.0);
            let quality_per_mille = (quality * 1000.0).round() as u16;
            Some(MediaPreference {
                quality_per_mille,
                position,
            })
        })
        .filter(|preference| preference.quality_per_mille > 0)
        .max_by(|a, b| {
            a.quality_per_mille
                .cmp(&b.quality_per_mille)
                .then_with(|| b.position.cmp(&a.position))
        })
}

pub fn prefers_html_over_feed(accept: &str) -> bool {
    match (
        best_preference(accept, &HTML_MEDIA_TYPES),
        best_preference(accept, &FEED_MEDIA_TYPES),
    ) {
        (Some(_), None) => true,
        (Some(html), Some(feed)) => {
            (html.quality_per_mille, feed.position) > (feed.quality_per_mille, html.position)
        }
        (None, _) => false,
    }
}

const OPDS_VARY: &str = "Accept, Accept-Language, Cookie";
const OPDS_CACHE_CONTROL: &str = "private, max-age=60";

fn with_opds_cache_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(VARY, HeaderValue::from_static(OPDS_VARY));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(OPDS_CACHE_CONTROL));
    response
}

fn feed_response(xml: String) -> Response {
    with_opds_cache_headers(([(CONTENT_TYPE, OPDS_MIME_TYPE)], xml).into_response())
}

#[derive(Debug, Deserialize, Default)]
pub struct OpdsRootQuery {
    pub format: Option<String>,
    pub page: Option<u32>,
    pub after: Option<Uuid>,
    pub before: Option<Uuid>,
}

#[derive(Debug, Deserialize, Default)]
pub struct OpdsPageQuery {
    pub page: Option<u32>,
    pub after: Option<Uuid>,
    pub before: Option<Uuid>,
}

impl OpdsPageQuery {
    fn page_request(&self) -> Result<PageRequest, DomainError> {
        page_request(self.page, OPDS_PAGE_SIZE, self.after, self.before)
    }
}

async fn paged_feed(
    state: &AppState,
    uri: &Uri,
    page: PageRequest,
    feed_type: OpdsFeedType,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    match state
        .generate_opds_feed_use_case
        .execute(feed_type, &lang.opds_feed_labels())
        .await
    {
        Ok(xml) => Ok(feed_response(xml)),
        Err(error) => stale_anchor_redirect(&error, page, uri).ok_or(error.into()),
    }
}

pub async fn root_opds_catalog(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
    Checked(Query(query)): Checked<Query<OpdsRootQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let accept = headers
        .get(axum::http::header::ACCEPT)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");

    let wants_html = query.format.as_deref() != Some("xml") && prefers_html_over_feed(accept);

    if wants_html {
        let position = OpdsPageQuery {
            page: query.page,
            after: query.after,
            before: query.before,
        };
        return render_opds_portal(state, lang, &uri, &headers, &position).await;
    }

    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Root, &lang.opds_feed_labels())
        .await?;
    Ok(feed_response(xml))
}

pub async fn kindle_portal(
    State(state): State<AppState>,
    uri: Uri,
    Checked(Query(query)): Checked<Query<OpdsPageQuery>>,
    headers: HeaderMap,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    render_opds_portal(state, lang, &uri, &headers, &query).await
}

async fn render_opds_portal(
    state: AppState,
    lang: crate::i18n::Language,
    uri: &Uri,
    headers: &HeaderMap,
    position: &OpdsPageQuery,
) -> Result<Response, AppError> {
    let origin = PublicOrigin::of_request(uri, headers, state.security.secure_cookies)?;
    let page = position.page_request()?;
    let result = match state
        .search_books_use_case
        .execute_page(&BookFilter::default(), None, page)
        .await
    {
        Ok(result) => result,
        Err(error) => return stale_anchor_redirect(&error, page, uri).ok_or(error.into()),
    };
    let pager = PagerState {
        base: uri.path().to_string(),
        page: result.page,
        page_count: result.page_count(),
        total: result.total,
        scope: CatalogScope::default(),
        per_page: None,
        first_id: result.items.first().map(|book| book.id),
        last_id: result.items.last().map(|book| book.id),
    };
    if pager.is_past_the_end() {
        return Err(DomainError::NotFound(format!(
            "Page {} is past the last page ({})",
            pager.page, pager.page_count
        ))
        .into());
    }
    let html = view! {
        <OpdsPortalPage books=result.items pager=Some(pager) lang=lang return_to=return_target(uri) kindle_address=origin.url_of("/kindle") />
    }
    .to_html();
    Ok(with_opds_cache_headers(Html(html).into_response()))
}

pub async fn all_books_opds(
    State(state): State<AppState>,
    uri: Uri,
    Checked(Query(query)): Checked<Query<OpdsPageQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let page = query.page_request()?;
    paged_feed(&state, &uri, page, OpdsFeedType::AllBooks(page), lang).await
}

pub async fn recent_books_opds(
    State(state): State<AppState>,
    uri: Uri,
    Checked(Query(query)): Checked<Query<OpdsPageQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let page = query.page_request()?;
    paged_feed(&state, &uri, page, OpdsFeedType::Recent(page), lang).await
}

#[derive(Debug, Deserialize)]
pub struct OpdsSearchQuery {
    pub q: Option<String>,
    pub page: Option<u32>,
    pub after: Option<Uuid>,
    pub before: Option<Uuid>,
}

pub async fn search_books_opds(
    State(state): State<AppState>,
    uri: Uri,
    Checked(Query(query)): Checked<Query<OpdsSearchQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let page = page_request(query.page, OPDS_PAGE_SIZE, query.after, query.before)?;
    let q = query.q.unwrap_or_default();
    paged_feed(&state, &uri, page, OpdsFeedType::Search(q, page), lang).await
}

pub async fn shelves_opds(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let viewer = current.signed_in()?;
    let shelves = state.manage_shelves_use_case.list(&viewer).await?;
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Shelves(shelves), &lang.opds_feed_labels())
        .await?;
    Ok(feed_response(xml))
}

pub async fn shelf_books_opds(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentUser>,
    uri: Uri,
    Checked(Path(id)): Checked<Path<Uuid>>,
    Checked(Query(query)): Checked<Query<OpdsPageQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let viewer = current.signed_in()?;
    let shelf = state.manage_shelves_use_case.visible(&viewer, id).await?;
    let page = query.page_request()?;
    paged_feed(&state, &uri, page, OpdsFeedType::Shelf(shelf, page), lang).await
}

#[derive(Debug, Deserialize, Default)]
pub struct OpdsIndexQuery {
    pub page: Option<u32>,
}

async fn index_feed(
    state: &AppState,
    kind: IndexKind,
    query: OpdsIndexQuery,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let page = PageRequest::new(query.page.unwrap_or(1), INDEX_PAGE_SIZE)?;
    let xml = state
        .generate_opds_feed_use_case
        .execute(OpdsFeedType::Index(kind, page), &lang.opds_feed_labels())
        .await?;
    Ok(feed_response(xml))
}

pub async fn authors_opds(
    State(state): State<AppState>,
    Checked(Query(query)): Checked<Query<OpdsIndexQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    index_feed(&state, IndexKind::Authors, query, lang).await
}

pub async fn series_index_opds(
    State(state): State<AppState>,
    Checked(Query(query)): Checked<Query<OpdsIndexQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    index_feed(&state, IndexKind::Series, query, lang).await
}

pub async fn author_books_opds(
    State(state): State<AppState>,
    uri: Uri,
    Checked(Path(id)): Checked<Path<Uuid>>,
    Checked(Query(query)): Checked<Query<OpdsPageQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let page = query.page_request()?;
    let feed = OpdsFeedType::IndexBooks(IndexKind::Authors, id, page);
    paged_feed(&state, &uri, page, feed, lang).await
}

pub async fn series_books_opds(
    State(state): State<AppState>,
    uri: Uri,
    Checked(Path(id)): Checked<Path<Uuid>>,
    Checked(Query(query)): Checked<Query<OpdsPageQuery>>,
    lang: crate::i18n::Language,
) -> Result<Response, AppError> {
    let page = query.page_request()?;
    let feed = OpdsFeedType::IndexBooks(IndexKind::Series, id, page);
    paged_feed(&state, &uri, page, feed, lang).await
}
