pub mod access;
pub mod app_passwords;
pub mod assets;
pub mod auth;
pub mod books;
pub mod devices;
pub mod error_pages;
pub mod file_response;
pub mod hardcover;
pub mod health;
pub mod import;
pub mod kosync;
pub mod language;
pub mod online_metadata;
pub mod opds;
pub mod page;
pub mod paging;
pub mod plugins;
pub mod reader_content;
pub mod reader_frame;
pub mod reading;
pub mod reading_status;
pub mod security_headers;
pub mod shelves;
pub mod smtp;
pub mod users;

use crate::assets::{APP_CSS_PATH, EMBEDDED_ASSETS, ISLANDS_ROUTE};
use crate::state::AppState;
use axum::extract::DefaultBodyLimit;
use axum::middleware::{from_fn, from_fn_with_state, map_response};
use axum::routing::{delete, get, patch, post, put};
use axum::Router;

const DEFAULT_BODY_LIMIT_BYTES: usize = 64 * 1024;
const METADATA_EDIT_BODY_LIMIT_BYTES: usize = 512 * 1024;
const UPLOAD_BODY_LIMIT_BYTES: usize = 1024 * 1024 * 1024;
pub const PLUGIN_UPLOAD_BODY_LIMIT_BYTES: usize = 51 * 1024 * 1024;

pub fn app_router(state: AppState) -> Router {
    let router = EMBEDDED_ASSETS
        .iter()
        .fold(Router::new(), |router, asset| {
            router.route(
                asset.path,
                get(move || async move { assets::serve_embedded_asset(asset) }),
            )
        })
        .route("/healthz", get(health::healthz))
        .route("/kosync/healthcheck", get(kosync::healthcheck))
        .route("/kosync/users/create", post(kosync::create_user))
        .route("/kosync/users/auth", get(kosync::authorize))
        .route("/kosync/syncs/progress", put(kosync::push_progress))
        .route(
            "/kosync/syncs/progress/:document",
            get(kosync::pull_progress),
        )
        .route(APP_CSS_PATH, get(assets::serve_app_css))
        .route(ISLANDS_ROUTE, get(assets::serve_islands_asset))
        .route(
            "/login",
            get(auth::render_login_page).post(auth::login_form),
        )
        .route("/fragments/books", get(page::render_catalog_fragment))
        .route("/set-language", get(language::handle_set_language))
        .route("/api/import/calibre/path", post(import::import_from_path))
        .route(
            "/api/import/calibre/upload",
            post(import::import_from_upload).layer(DefaultBodyLimit::max(UPLOAD_BODY_LIMIT_BYTES)),
        )
        .route("/api/settings/smtp", get(smtp::get_smtp_config_api))
        .route("/api/settings/smtp/test", post(smtp::test_smtp_api))
        .route(
            "/api/devices",
            get(devices::list_devices).post(devices::create_device_json),
        )
        .route(
            "/api/devices/form",
            get(devices::redirect_to_devices_settings).post(devices::create_device_form),
        )
        .route("/api/devices/:id", delete(devices::delete_device))
        .route("/api/devices/:id/delete", post(devices::delete_device_form))
        .route("/opds", get(opds::root_opds_catalog))
        .route("/opds/books", get(opds::all_books_opds))
        .route("/opds/recent", get(opds::recent_books_opds))
        .route("/opds/search", get(opds::search_books_opds))
        .route("/opds/authors", get(opds::authors_opds))
        .route("/opds/authors/:id", get(opds::author_books_opds))
        .route("/opds/series", get(opds::series_index_opds))
        .route("/opds/series/:id", get(opds::series_books_opds))
        .route("/opds/shelves", get(opds::shelves_opds))
        .route("/opds/shelves/:id", get(opds::shelf_books_opds))
        .route(
            "/api/shelves",
            get(shelves::list_shelves).post(shelves::create_shelf),
        )
        .route(
            "/api/shelves/:id",
            patch(shelves::rename_shelf).delete(shelves::delete_shelf),
        )
        .route(
            "/api/books/:id/reading-status",
            get(reading_status::reading_status)
                .put(reading_status::set_reading_status)
                .delete(reading_status::clear_reading_status),
        )
        .route(
            "/api/shelves/:id/books/:book_id",
            put(shelves::add_book_to_shelf).delete(shelves::remove_book_from_shelf),
        )
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/me", get(auth::current_user))
        .route("/api/auth/register", post(auth::register))
        .route("/api/books", get(books::list_or_search_books))
        .route(
            "/api/books/:id",
            patch(books::update_book_metadata)
                .delete(books::delete_book_api)
                .layer(DefaultBodyLimit::max(METADATA_EDIT_BODY_LIMIT_BYTES)),
        )
        .route("/api/books/:id/delete", post(books::delete_book_form))
        .route(
            "/api/books/:id/cover",
            put(online_metadata::apply_online_cover),
        )
        .route(
            "/api/metadata/lookup",
            get(online_metadata::look_up_metadata),
        )
        .route(
            "/api/metadata/covers/:source/:reference",
            get(online_metadata::preview_online_cover),
        )
        .route(
            "/api/books/upload",
            post(books::upload_book).layer(DefaultBodyLimit::max(UPLOAD_BODY_LIMIT_BYTES)),
        )
        .route(
            "/api/books/:file_id/download",
            get(books::download_book_file),
        )
        .route("/api/books/:file_id/stream", get(books::stream_book_file))
        .route(
            "/api/books/:file_id/pdf-page/:page",
            get(books::render_pdf_page),
        )
        .route(
            "/api/books/:file_id/chapter/:page",
            get(books::read_book_chapter).layer(from_fn(reader_frame::frame_error_pages)),
        )
        .route(
            "/api/books/:file_id/chapter-html/:page",
            get(reader_content::redirect_to_chapter)
                .layer(from_fn(reader_frame::frame_error_pages)),
        )
        .route(
            "/api/books/:file_id/reader-position/:view_id",
            get(reader_content::current_reader_position),
        )
        .route(
            "/api/books/:file_id/progress",
            get(reading::reading_progress).put(reading::save_reading_progress),
        )
        .route(
            "/api/books/:file_id/bookmarks",
            get(reading::list_bookmarks).post(reading::add_bookmark),
        )
        .route("/api/bookmarks/:id", delete(reading::delete_bookmark))
        .route("/api/books/:file_id/compress", post(books::compress_book))
        .route(
            "/api/books/:file_id/send-to-device",
            post(books::send_book_to_device),
        )
        .route(
            "/api/deliveries/:delivery_id",
            get(books::delivery_progress),
        )
        .route("/api/covers/:book_id", get(books::get_book_cover))
        .route("/opds/covers/:book_id", get(books::get_book_cover))
        .route(
            "/opds/books/:file_id/download",
            get(books::download_book_file),
        )
        .route("/api/plugins", get(plugins::list_plugins))
        .route(
            "/api/plugins/upload",
            post(plugins::upload_plugin)
                .layer(DefaultBodyLimit::max(PLUGIN_UPLOAD_BODY_LIMIT_BYTES)),
        )
        .route("/api/plugins/:id/delete", post(plugins::delete_plugin_form))
        .route("/api/plugins/:id", delete(plugins::delete_plugin_api))
        .route(
            "/api/plugins/:id/config",
            get(plugins::get_plugin_config)
                .put(plugins::save_plugin_config_json)
                .post(plugins::save_plugin_config_form),
        )
        .route_layer(from_fn_with_state(state.clone(), access::access_guard))
        .merge(page_router(state.clone()))
        .merge(reader_content_router(state.clone()))
        .fallback(error_pages::unknown_route)
        .layer(DefaultBodyLimit::max(DEFAULT_BODY_LIMIT_BYTES))
        .with_state(state);
    security_headers::with_security_headers(router)
}

fn page_router(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/", get(page::render_index_page))
        .route("/reader/:file_id", get(page::render_reader_page))
        .route("/settings", get(devices::render_devices_settings_page))
        .route(
            "/settings/devices",
            get(devices::render_devices_settings_page).post(devices::create_device_form),
        )
        .route(
            "/settings/smtp",
            get(smtp::render_smtp_settings).post(smtp::handle_save_smtp_form),
        )
        .route("/settings/plugins", get(page::render_settings_page))
        .route("/settings/import", get(import::render_import_page))
        .route(
            "/settings/users",
            get(users::render_users_page).post(users::create_user_form),
        )
        .route("/settings/users/:id/role", post(users::change_role_form))
        .route(
            "/settings/users/:id/password",
            post(users::reset_password_form),
        )
        .route("/settings/users/:id/delete", post(users::delete_user_form))
        .route("/account", get(users::render_account_page))
        .route("/account/password", post(users::change_own_password_form))
        .route(
            "/account/app-passwords",
            post(app_passwords::create_app_password_form),
        )
        .route(
            "/account/app-passwords/:id/delete",
            post(app_passwords::revoke_app_password_form),
        )
        .route(
            "/account/hardcover/connect",
            post(hardcover::connect_hardcover),
        )
        .route(
            "/account/hardcover/cancel",
            post(hardcover::cancel_hardcover_link),
        )
        .route("/account/hardcover/sync", post(hardcover::sync_hardcover))
        .route(
            "/account/hardcover/disconnect",
            post(hardcover::disconnect_hardcover),
        )
        .route("/api/hardcover/link", get(hardcover::hardcover_link_state))
        .route("/opds/portal", get(opds::kindle_portal))
        .route("/kindle", get(opds::kindle_portal))
        .route_layer(from_fn_with_state(state, access::access_guard))
        .route_layer(from_fn(error_pages::html_error_pages))
}

fn reader_content_router(state: AppState) -> Router<AppState> {
    Router::new()
        .route(
            "/api/books/:file_id/content/*path",
            get(reader_content::serve_authenticated_content),
        )
        .route(
            "/reader-content/:grant/:prefs/*path",
            get(reader_content::serve_granted_content),
        )
        .route_layer(from_fn_with_state(state, access::access_guard))
        .route_layer(map_response(reader_content::harden_error_response))
        .route_layer(from_fn(reader_frame::frame_error_pages))
}
