use crate::components::catalog_nav::{PagerState, CATALOG_PAGE_SIZE};
use crate::components::form_notice::{CatalogNotice, UploadReport};
use crate::components::language_switch::return_target;
use crate::components::{AppLayout, BookGrid, SettingsPage};
use crate::error::AppError;
use crate::extract::Checked;
use crate::i18n::Language;
use crate::routes::books::SearchQuery;
use crate::routes::paging::{relocated_page_location, stale_anchor_redirect};
use crate::security::CurrentUser;
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::http::Uri;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Extension;
use domain::{BookSummary, User, UserRole};
use islands::SignedInUser;
use leptos::prelude::*;

enum CatalogPage {
    Listed(Vec<BookSummary>, Box<PagerState>),
    Moved(Response),
}

async fn catalog_page(
    state: &AppState,
    params: &SearchQuery,
    viewer: Option<&User>,
    uri: &Uri,
) -> Result<CatalogPage, AppError> {
    let page = params.page_request(CATALOG_PAGE_SIZE)?;
    let (filter, scope) = params.checked_search(state, viewer).await?;
    let result = match state
        .search_books_use_case
        .execute_page(&filter, params.sort_order()?, page)
        .await
    {
        Err(error) => {
            return stale_anchor_redirect(&error, page, uri)
                .map(CatalogPage::Moved)
                .ok_or(error.into())
        }
        Ok(result) => result,
    };
    let pager = PagerState {
        base: "/".to_string(),
        page: result.page,
        page_count: result.page_count(),
        total: result.total,
        scope,
        per_page: params.per_page,
        first_id: result.items.first().map(|book| book.id),
        last_id: result.items.last().map(|book| book.id),
    };
    Ok(CatalogPage::Listed(result.items, Box::new(pager)))
}

#[derive(serde::Deserialize, Default)]
pub struct CatalogNoticeQuery {
    pub upload_error: Option<String>,
    pub uploaded: Option<usize>,
    pub to_check: Option<String>,
    pub status: Option<String>,
}

pub async fn render_index_page(
    State(state): State<AppState>,
    Checked(Query(notice)): Checked<Query<CatalogNoticeQuery>>,
    Extension(CurrentUser(viewer)): Extension<CurrentUser>,
    uri: Uri,
    Checked(Query(params)): Checked<Query<SearchQuery>>,
    lang: Language,
) -> Result<Response, AppError> {
    let (books, pager) = match catalog_page(&state, &params, viewer.as_ref(), &uri).await? {
        CatalogPage::Listed(books, pager) => (books, *pager),
        CatalogPage::Moved(redirect) => return Ok(redirect),
    };
    let catalog_notice = notice.status.as_deref().and_then(CatalogNotice::from_code);
    if catalog_notice == Some(CatalogNotice::BookDeleted) && pager.is_past_the_end() {
        let last_page = relocated_page_location(&uri, pager.page_count);
        return Ok(Redirect::to(&last_page).into_response());
    }
    let can_delete = viewer
        .as_ref()
        .is_some_and(|user| user.role == UserRole::Admin);
    let shelves = match viewer.as_ref() {
        Some(user) => state.manage_shelves_use_case.list(user).await?,
        None => Vec::new(),
    };
    let rendered_html = view! {
        <AppLayout
            shelves=shelves
            books=books
            scope=pager.scope.clone()
            lang=lang
            pager=Some(pager)
            return_to=return_target(&uri)
            upload_report=UploadReport::from_query(
                notice.uploaded,
                notice.upload_error.as_deref(),
                notice.to_check.as_deref(),
            )
            catalog_notice=catalog_notice
            can_delete=can_delete
            signed_in=viewer.map(|user| SignedInUser {
                username: user.username,
                role: user.role.to_string(),
            })
        />
    }
    .to_html();
    Ok(Html(rendered_html).into_response())
}

pub async fn render_catalog_fragment(
    State(state): State<AppState>,
    Extension(CurrentUser(viewer)): Extension<CurrentUser>,
    uri: Uri,
    Checked(Query(params)): Checked<Query<SearchQuery>>,
    lang: Language,
) -> Result<Response, AppError> {
    let (books, pager) = match catalog_page(&state, &params, viewer.as_ref(), &uri).await? {
        CatalogPage::Listed(books, pager) => (books, *pager),
        CatalogPage::Moved(redirect) => return Ok(redirect),
    };
    let can_delete = viewer
        .as_ref()
        .is_some_and(|user| user.role == UserRole::Admin);
    let fragment = view! {
        <BookGrid
            books=books
            scope=pager.scope.clone()
            lang=lang
            pager=Some(pager)
            can_delete=can_delete
        />
    }
    .to_html();
    Ok(Html(fragment).into_response())
}

#[derive(serde::Deserialize, Default)]
pub struct SettingsPageQuery {
    pub status: Option<String>,
}

pub async fn render_settings_page(
    State(state): State<AppState>,
    uri: Uri,
    Checked(Query(query)): Checked<Query<SettingsPageQuery>>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let plugins = state.list_plugins_use_case.execute().await?;
    let rendered_html = view! {
        <SettingsPage plugins=plugins lang=lang status=query.status return_to=return_target(&uri) upload_allowed=state.security.allow_plugin_upload />
    }
    .to_html();
    Ok(Html(rendered_html))
}

async fn reader_memory(
    state: &AppState,
    viewer: Option<&domain::User>,
    file_id: uuid::Uuid,
    epub_chapters: Option<usize>,
) -> Result<Option<crate::components::ReaderMemory>, AppError> {
    let (Some(reader), Some(chapters)) = (viewer, epub_chapters) else {
        return Ok(None);
    };
    let tracking = &state.track_reading_use_case;
    let resume = tracking
        .resume_point(reader, file_id, chapters)
        .await?
        .map(|locator| islands::ReadingPlace {
            chapter: locator.chapter as usize,
            progress: locator.progress,
        });
    let bookmarks = tracking
        .bookmarks(reader, file_id)
        .await?
        .into_iter()
        .map(|bookmark| islands::BookmarkItem {
            id: bookmark.id.to_string(),
            chapter: bookmark.locator.chapter as usize,
            progress: bookmark.locator.progress,
            label: bookmark.label,
        })
        .collect();
    Ok(Some(crate::components::ReaderMemory { resume, bookmarks }))
}

pub async fn render_reader_page(
    State(state): State<AppState>,
    Extension(CurrentUser(viewer)): Extension<CurrentUser>,
    uri: Uri,
    Checked(axum::extract::Path(file_id)): Checked<axum::extract::Path<uuid::Uuid>>,
    lang: Language,
) -> Result<Html<String>, AppError> {
    let readable = state
        .read_book_chapter_use_case
        .open_for_reading(file_id)
        .await?;
    let summary = state.search_books_use_case.find_by_file_id(file_id).await?;
    let pdf_pages = match readable.file.format {
        domain::BookFormat::Pdf => state
            .read_pdf_page_use_case
            .page_sizes(file_id)
            .await
            .ok()
            .filter(|pages| !pages.is_empty()),
        domain::BookFormat::Epub => None,
    };
    let contents = match (&pdf_pages, readable.file.format) {
        (Some(_), domain::BookFormat::Pdf) => state
            .read_pdf_page_use_case
            .outline(file_id)
            .await
            .unwrap_or_default(),
        _ => readable.contents,
    };

    let memory = reader_memory(&state, viewer.as_ref(), file_id, readable.epub_chapters).await?;
    let rendered_html = view! {
        <crate::components::ReaderPage
            book=summary
            file=readable.file
            epub_chapters=readable.epub_chapters
            pdf_pages=pdf_pages
            contents=contents
            lang=lang
            return_to=return_target(&uri)
            memory=memory
        />
    }
    .to_html();
    Ok(Html(rendered_html))
}
