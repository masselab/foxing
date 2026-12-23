use crate::components::catalog_nav::{CatalogScope, ShelfScope};
use crate::components::form_notice::{distinct_fields, CatalogNotice, UploadProblem, UploadReport};
use crate::delivery_tracker::DeliveryProgress;
use crate::error::{client_error_status, input_field, AppError};
use crate::extract::Checked;
use crate::i18n::Language;
use crate::reader_limits::{deadline_body, detached_chunks, ReaderClient};
use crate::routes::file_response::{book_file_response, Disposition};
use crate::routes::paging::{catalog_location_with_notice, page_request, stale_anchor_redirect};
use crate::security::{prefers_html, CurrentUser};
use crate::state::AppState;
use application::{BookMetadataEdit, PlannedDelivery, UploadedBook};
use axum::body::Body;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::Uri;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Redirect;
use axum::response::{IntoResponse, Response};
use axum::Extension;
use axum::Json;
use domain::{
    BookFilter, BookFormat, BookSortOrder, DomainError, LanguageCode, MessageLocale, PageRequest,
    User,
};
use futures_util::{StreamExt, TryStreamExt};
use infrastructure::text::html_to_plain_text;
use serde::Deserialize;
use std::io;
use std::path::Path as FilePath;
use uuid::Uuid;

#[derive(Deserialize, Debug, Default, Clone)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub format: Option<String>,
    pub sort: Option<String>,
    pub author: Option<String>,
    pub series: Option<String>,
    pub tag: Option<String>,
    #[serde(rename = "language")]
    pub lang_filter: Option<String>,
    pub publisher: Option<String>,
    pub shelf: Option<Uuid>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub after: Option<Uuid>,
    pub before: Option<Uuid>,
}

pub const API_DEFAULT_PER_PAGE: u32 = 100;

impl SearchQuery {
    pub fn format_filter(&self) -> Result<Option<BookFormat>, DomainError> {
        match self.format.as_deref().map(str::trim) {
            Some(format) if !format.is_empty() && format != "all" => {
                BookFormat::from_extension(format).map(Some)
            }
            _ => Ok(None),
        }
    }

    fn filter(&self) -> Result<BookFilter, DomainError> {
        Ok(BookFilter {
            text: self.q.clone(),
            format: self.format_filter()?,
            author: self.author.clone(),
            series: self.series.clone(),
            tag: self.tag.clone(),
            language: self
                .lang_filter
                .as_deref()
                .filter(|code| !code.trim().is_empty())
                .map(LanguageCode::parse)
                .transpose()?,
            publisher: self.publisher.clone(),
            shelf: self.shelf,
        })
    }

    pub fn scope(&self) -> CatalogScope {
        CatalogScope {
            query: self.q.clone(),
            format: self.format.clone(),
            sort: self.sort.clone(),
            author: self.author.clone(),
            series: self.series.clone(),
            tag: self.tag.clone(),
            language: self.lang_filter.clone(),
            publisher: self.publisher.clone(),
            shelf: None,
        }
    }

    pub async fn checked_search(
        &self,
        state: &AppState,
        viewer: Option<&User>,
    ) -> Result<(BookFilter, CatalogScope), AppError> {
        let filter = self.filter()?;
        let mut scope = self.scope();
        if let Some(id) = self.shelf {
            let shelf = match viewer {
                Some(viewer) => state.manage_shelves_use_case.visible(viewer, id).await?,
                None => return Err(DomainError::NotFound(format!("Shelf '{id}' not found")).into()),
            };
            scope.shelf = Some(ShelfScope {
                id,
                name: shelf.name,
            });
        }
        Ok((filter, scope))
    }

    pub fn sort_order(&self) -> Result<Option<BookSortOrder>, DomainError> {
        match self.sort.as_deref().map(str::trim) {
            Some(sort) if !sort.is_empty() => BookSortOrder::from_str_opt(sort).map(Some),
            _ => Ok(None),
        }
    }

    pub fn page_request(&self, default_per_page: u32) -> Result<PageRequest, DomainError> {
        page_request(
            self.page,
            self.per_page.unwrap_or(default_per_page),
            self.after,
            self.before,
        )
    }
}

pub async fn list_or_search_books(
    State(state): State<AppState>,
    Extension(CurrentUser(viewer)): Extension<CurrentUser>,
    uri: Uri,
    Checked(Query(params)): Checked<Query<SearchQuery>>,
) -> Result<Response, AppError> {
    let page = params.page_request(API_DEFAULT_PER_PAGE)?;
    let (filter, _) = params.checked_search(&state, viewer.as_ref()).await?;
    let result = match state
        .search_books_use_case
        .execute_page(&filter, params.sort_order()?, page)
        .await
    {
        Err(error) => return stale_anchor_redirect(&error, page, &uri).ok_or(error.into()),
        Ok(result) => result,
    };
    let mut headers = HeaderMap::new();
    headers.insert("x-total-count", axum::http::HeaderValue::from(result.total));
    Ok((headers, Json(result.items)).into_response())
}

struct FileUpload {
    file_name: String,
    outcome: Result<UploadedBook, DomainError>,
}

#[derive(serde::Serialize)]
struct FileUploadResult {
    file_name: String,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    book: Option<UploadedBook>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

impl From<FileUpload> for FileUploadResult {
    fn from(upload: FileUpload) -> Self {
        let file_name = upload.file_name;
        match upload.outcome {
            Ok(book) => Self {
                file_name,
                status: "added",
                book: Some(book),
                error: None,
            },
            Err(error) => Self {
                status: UploadProblem::of_file(&error).code(),
                error: Some(match client_error_status(&error) {
                    Some(_) => error.to_string(),
                    None => {
                        tracing::warn!("Upload of '{file_name}' failed: {error}");
                        "The file could not be stored".to_string()
                    }
                }),
                file_name,
                book: None,
            },
        }
    }
}

fn browser_upload_report(uploads: &[FileUpload]) -> UploadReport {
    UploadReport {
        added: Some(
            uploads
                .iter()
                .filter(|upload| upload.outcome.is_ok())
                .count(),
        ),
        refused: uploads
            .iter()
            .filter_map(|upload| upload.outcome.as_ref().err())
            .map(UploadProblem::of_file)
            .collect(),
        to_check: distinct_fields(
            uploads
                .iter()
                .filter_map(|upload| upload.outcome.as_ref().ok())
                .flat_map(|uploaded| uploaded.fields_to_check.iter().copied())
                .map(input_field),
        ),
    }
}

pub async fn upload_book(
    State(state): State<AppState>,
    headers: HeaderMap,
    Checked(multipart): Checked<Multipart>,
) -> Result<Response, AppError> {
    let is_browser_form = prefers_html(&headers);
    let mut uploads = store_uploads(&state, multipart).await?;
    if uploads.len() > 1 {
        if is_browser_form {
            let report = browser_upload_report(&uploads);
            return Ok(Redirect::to(&format!("/?{}", report.query())).into_response());
        }
        let results: Vec<FileUploadResult> = uploads.into_iter().map(Into::into).collect();
        return Ok(Json(results).into_response());
    }
    let single = uploads.pop().ok_or_else(no_file_uploaded)?;
    match single.outcome {
        Ok(uploaded) if !is_browser_form => {
            Ok((StatusCode::CREATED, Json(uploaded)).into_response())
        }
        Ok(_) => {
            let report = browser_upload_report(std::slice::from_ref(&single));
            Ok(Redirect::to(&format!("/?{}", report.query())).into_response())
        }
        Err(error) => match UploadProblem::from_error(&error).filter(|_| is_browser_form) {
            Some(problem) => {
                let report = UploadReport {
                    added: None,
                    refused: vec![problem],
                    to_check: Vec::new(),
                };
                Ok(Redirect::to(&format!("/?{}", report.query())).into_response())
            }
            None => Err(error.into()),
        },
    }
}

fn no_file_uploaded() -> DomainError {
    DomainError::ValidationError("No file was uploaded in the request".to_string())
}

async fn store_uploads(
    state: &AppState,
    mut multipart: Multipart,
) -> Result<Vec<FileUpload>, DomainError> {
    let mut uploads = Vec::new();
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(_) if !uploads.is_empty() => break,
            Err(e) => {
                return Err(DomainError::ValidationError(format!(
                    "Invalid multipart payload: {e}"
                )))
            }
        };
        if field.name() != Some("file") && field.file_name().is_none() {
            continue;
        }
        let file_name = field.file_name().unwrap_or_default().to_string();
        let outcome = store_file(state, field).await;
        uploads.push(FileUpload { file_name, outcome });
    }
    if uploads.is_empty() {
        return Err(no_file_uploaded());
    }
    Ok(uploads)
}

async fn store_file(
    state: &AppState,
    field: axum::extract::multipart::Field<'_>,
) -> Result<UploadedBook, DomainError> {
    let filename = field
        .file_name()
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            DomainError::ValidationError("Uploaded multipart field has no filename".to_string())
        })?;

    let extension = FilePath::new(&filename)
        .extension()
        .and_then(|ext| ext.to_str())
        .ok_or_else(|| {
            DomainError::ValidationError(format!("File '{filename}' must have an extension"))
        })?;

    let format = BookFormat::from_extension(extension)?;

    let byte_stream = field
        .map_err(|e| io::Error::new(io::ErrorKind::ConnectionAborted, e.to_string()))
        .boxed();

    state
        .upload_use_case
        .execute(format, &filename, byte_stream)
        .await
}

pub async fn download_book_file(
    State(state): State<AppState>,
    Checked(Path(file_id)): Checked<Path<Uuid>>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    book_file_response(&state, file_id, Disposition::Attachment, &headers).await
}

pub async fn get_book_cover(
    State(state): State<AppState>,
    Checked(Path(book_id)): Checked<Path<Uuid>>,
) -> Result<impl IntoResponse, AppError> {
    let (cover_path, stream) = state.get_book_cover_use_case.execute(book_id).await?;

    let extension = FilePath::new(&cover_path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    let mime = match extension.as_deref() {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("jpg" | "jpeg") => "image/jpeg",
        _ => "application/octet-stream",
    };

    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, axum::http::HeaderValue::from_static(mime));
    headers.insert(
        axum::http::header::X_CONTENT_TYPE_OPTIONS,
        axum::http::HeaderValue::from_static("nosniff"),
    );

    let body = Body::from_stream(stream);
    Ok((headers, body))
}

pub async fn stream_book_file(
    State(state): State<AppState>,
    Checked(Path(file_id)): Checked<Path<Uuid>>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    book_file_response(&state, file_id, Disposition::Inline, &headers).await
}

#[derive(Deserialize)]
pub struct PdfPageQuery {
    width: u32,
}

pub async fn render_pdf_page(
    State(state): State<AppState>,
    Checked(Path((file_id, page))): Checked<Path<(Uuid, usize)>>,
    Checked(Query(query)): Checked<Query<PdfPageQuery>>,
) -> Result<Response, AppError> {
    let image = state
        .read_pdf_page_use_case
        .render(file_id, page, query.width)
        .await?;
    let headers = [
        (CONTENT_TYPE, "image/png"),
        (axum::http::header::CACHE_CONTROL, "private, max-age=86400"),
        (axum::http::header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((headers, Body::from(bytes::Bytes::from_owner(image))).into_response())
}

#[derive(Default)]
struct ByteCounter(u64);

impl std::io::Write for ByteCounter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn chapter_serialization_failed(page: usize, error: serde_json::Error) -> DomainError {
    DomainError::Internal(format!("Cannot serialize chapter {page}: {error}"))
}

pub async fn read_book_chapter(
    State(state): State<AppState>,
    Extension(client): Extension<ReaderClient>,
    Checked(Path((file_id, page))): Checked<Path<(Uuid, usize)>>,
) -> Result<Response, AppError> {
    let documents = &state.reader_gates.documents;
    let located = state
        .read_book_chapter_use_case
        .locate(file_id, page)
        .await?;
    let mut reservation = documents.reserve(&client, located.declared_bytes()).await?;
    let chapter = state.read_book_chapter_use_case.read(located).await?;
    let mut counter = ByteCounter::default();
    serde_json::to_writer(&mut counter, &chapter)
        .map_err(|e| chapter_serialization_failed(page, e))?;
    documents
        .cover(
            &client,
            &mut reservation,
            chapter.html_content.len() as u64 + counter.0,
        )
        .await?;
    let mut json = Vec::with_capacity(counter.0 as usize);
    serde_json::to_writer(&mut json, &chapter)
        .map_err(|e| chapter_serialization_failed(page, e))?;
    drop(chapter);
    reservation.shrink_to(json.len() as u64);
    Ok((
        [(CONTENT_TYPE, "application/json")],
        deadline_body(
            detached_chunks(bytes::Bytes::from(json)),
            reservation,
            state.reader_gates.send_pace,
        ),
    )
        .into_response())
}

pub async fn compress_book(
    State(state): State<AppState>,
    Checked(Path(file_id)): Checked<Path<Uuid>>,
) -> Result<impl IntoResponse, AppError> {
    let summary = state.compress_book_use_case.execute(file_id).await?;
    Ok(Json(summary))
}

#[derive(Debug, serde::Deserialize)]
pub struct UpdateBookMetadataRequest {
    pub title: String,
    pub authors: String,
    pub description: Option<String>,
    pub series: Option<String>,
    pub series_index: Option<String>,
    #[serde(default)]
    pub tags: String,
    pub publisher: Option<String>,
    pub published: Option<String>,
    #[serde(default)]
    pub languages: String,
    pub isbn: Option<String>,
}

pub async fn update_book_metadata(
    State(state): State<AppState>,
    Checked(Path(book_id)): Checked<Path<Uuid>>,
    Checked(Json(payload)): Checked<Json<UpdateBookMetadataRequest>>,
) -> Result<impl IntoResponse, AppError> {
    let updated = state
        .update_book_metadata_use_case
        .execute(
            book_id,
            BookMetadataEdit {
                title: payload.title,
                authors: payload.authors,
                description: payload
                    .description
                    .map(|description| html_to_plain_text(&description)),
                series: payload.series,
                series_index: payload.series_index,
                tags: payload.tags,
                publisher: payload.publisher,
                published: payload.published,
                languages: payload.languages,
                isbn: payload.isbn,
            },
        )
        .await?;
    Ok(Json(updated))
}

#[derive(Debug, serde::Deserialize)]
pub struct SendToDeviceRequest {
    pub recipient_email: String,
}

#[derive(Debug, serde::Serialize)]
pub struct DeliveryStarted {
    pub delivery_id: Uuid,
}

pub async fn send_book_to_device(
    State(state): State<AppState>,
    Extension(CurrentUser(viewer)): Extension<CurrentUser>,
    Checked(Path(file_id)): Checked<Path<Uuid>>,
    lang: Language,
    Checked(Json(payload)): Checked<Json<SendToDeviceRequest>>,
) -> Result<impl IntoResponse, AppError> {
    let sender = viewer
        .ok_or_else(|| DomainError::AuthenticationError("Authentication required".to_string()))?;
    let planned = state
        .send_book_to_device_use_case
        .plan(file_id, &payload.recipient_email, &sender)
        .await?;
    state.delivery_gate.admit(sender.id)?;
    let delivery_id = state.deliveries.start(sender.id);
    tokio::spawn(deliver(
        state,
        delivery_id,
        sender.id,
        planned,
        lang.message_locale(),
    ));
    Ok((StatusCode::ACCEPTED, Json(DeliveryStarted { delivery_id })))
}

async fn deliver(
    state: AppState,
    delivery_id: Uuid,
    sender: Uuid,
    planned: PlannedDelivery,
    locale: MessageLocale,
) {
    let file_id = planned.file_id;
    let size_bytes = planned.size_bytes;
    let recipient_domain = planned
        .recipient
        .as_str()
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .to_string();
    let sent = match state
        .delivery_gate
        .hold(size_bytes, &state.reader_gates.memory)
        .await
    {
        Ok(_hold) => state
            .send_book_to_device_use_case
            .send(planned, locale)
            .await
            .map(|_| ()),
        Err(busy) => Err(busy),
    };
    tracing::info!(
        account = %sender,
        file = %file_id,
        recipient_domain = %recipient_domain,
        size_bytes,
        delivered = sent.is_ok(),
        "book sent by email"
    );
    let progress = match sent {
        Ok(()) => DeliveryProgress::Sent,
        Err(failure) => {
            tracing::warn!(account = %sender, file = %file_id, "book delivery failed: {failure}");
            DeliveryProgress::Failed {
                status: AppError(failure).into_response().status().as_u16(),
            }
        }
    };
    state.deliveries.finish(delivery_id, sender, progress);
}

pub async fn delivery_progress(
    State(state): State<AppState>,
    Extension(CurrentUser(viewer)): Extension<CurrentUser>,
    Checked(Path(delivery_id)): Checked<Path<Uuid>>,
) -> Result<Json<DeliveryProgress>, AppError> {
    let viewer = viewer
        .ok_or_else(|| DomainError::AuthenticationError("Authentication required".to_string()))?;
    state
        .deliveries
        .progress_seen_by(delivery_id, viewer.id)
        .map(Json)
        .ok_or_else(|| AppError(DomainError::NotFound("Delivery not found".to_string())))
}

async fn remove_book_and_caches(state: &AppState, book_id: Uuid) -> Result<(), DomainError> {
    let deleted = state.delete_book_use_case.execute(book_id).await?;
    for file_id in deleted.file_ids {
        state.reader_positions.remove_file(file_id);
        state.content_reader.evict_file(file_id);
        state.read_pdf_page_use_case.evict_file(file_id);
    }
    Ok(())
}

pub async fn delete_book_api(
    State(state): State<AppState>,
    Checked(Path(book_id)): Checked<Path<Uuid>>,
) -> Result<impl IntoResponse, AppError> {
    remove_book_and_caches(&state, book_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_book_form(
    State(state): State<AppState>,
    Checked(Path(book_id)): Checked<Path<Uuid>>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    remove_book_and_caches(&state, book_id).await?;
    if prefers_html(&headers) {
        let location = catalog_location_with_notice(&headers, CatalogNotice::BookDeleted);
        Ok(Redirect::to(&location).into_response())
    } else {
        Ok(StatusCode::NO_CONTENT.into_response())
    }
}
