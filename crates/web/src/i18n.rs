use crate::components::catalog_nav::ScopeFilter;
use crate::routes::kosync::KOSYNC_PATH;
use axum::extract::FromRequestParts;
use axum::http::header::{ACCEPT_LANGUAGE, COOKIE};
use axum::http::request::Parts;
use chrono::{DateTime, Locale, Utc};
use domain::{MAX_AUTHOR_BYLINE_CHARS, MAX_BOOK_DESCRIPTION_CHARS, MAX_BOOK_TITLE_CHARS};
use fluent_langneg::{negotiate_languages, NegotiationStrategy};
use fluent_templates::fluent_bundle::FluentValue;
use fluent_templates::{langid, LanguageIdentifier, Loader};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportProblem {
    PathImportDisabled,
    OutsideImportRoot,
    NotFound,
    NotACalibreLibrary,
    TooLarge,
    Refused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    Fr,
    #[default]
    En,
}

impl Language {
    pub fn from_code(code: &str) -> Option<Self> {
        let clean = code.trim().to_ascii_lowercase();
        if clean.starts_with("en") {
            Some(Self::En)
        } else if clean.starts_with("fr") {
            Some(Self::Fr)
        } else {
            None
        }
    }

    pub fn toggle(&self) -> Self {
        match self {
            Self::Fr => Self::En,
            Self::En => Self::Fr,
        }
    }

    pub fn upload_problem(&self, problem: crate::components::form_notice::UploadProblem) -> String {
        use crate::components::form_notice::UploadProblem;
        match problem {
            UploadProblem::Duplicate => self.upload_duplicate().to_string(),
            UploadProblem::Unreadable => self.upload_unreadable().to_string(),
            UploadProblem::Unsupported => self.upload_unsupported().to_string(),
            UploadProblem::Invalid => self.upload_invalid().to_string(),
            UploadProblem::Failed => self.upload_failed().to_string(),
            UploadProblem::UnusableMetadata => self.text_with(
                "upload_unusable_metadata",
                &[
                    ("title_max", MAX_BOOK_TITLE_CHARS.into()),
                    ("author_max", MAX_AUTHOR_BYLINE_CHARS.into()),
                    ("description_max", MAX_BOOK_DESCRIPTION_CHARS.into()),
                ],
            ),
        }
    }

    pub fn books_added(&self, count: usize) -> String {
        self.text_with("upload_books_added", &[("count", count.into())])
    }

    pub fn details_to_check(&self, fields: &[islands::InputField]) -> String {
        let names: Vec<&str> = fields
            .iter()
            .map(|field| field.name(self.island_lang()))
            .collect();
        self.text_with(
            "upload_details_to_check",
            &[("fields", names.join(", ").into())],
        )
    }

    pub fn files_refused(
        &self,
        count: usize,
        problem: crate::components::form_notice::UploadProblem,
    ) -> String {
        let reason = self.text(&format!("upload_reason_{}", problem.code()));
        self.text_with(
            "upload_files_refused",
            &[("count", count.into()), ("reason", reason.into())],
        )
    }

    pub fn catalog_notice(
        &self,
        notice: crate::components::form_notice::CatalogNotice,
    ) -> &'static str {
        use crate::components::form_notice::CatalogNotice;
        match notice {
            CatalogNotice::BookDeleted => self.catalog_notice_book_deleted(),
        }
    }

    pub fn import_failed(&self, problem: ImportProblem) -> String {
        let reason = match problem {
            ImportProblem::PathImportDisabled => self.import_failed_path_import_disabled(),
            ImportProblem::OutsideImportRoot => self.import_failed_outside_import_root(),
            ImportProblem::NotFound => self.import_failed_not_found(),
            ImportProblem::NotACalibreLibrary => self.import_failed_not_a_calibre_library(),
            ImportProblem::TooLarge => self.import_failed_too_large(),
            ImportProblem::Refused => self.import_failed_refused(),
        };
        self.text_with("import_failed", &[("reason", reason.into())])
    }

    pub fn reader_frame_error(&self, status: axum::http::StatusCode) -> &'static str {
        use axum::http::StatusCode;
        match status {
            StatusCode::NOT_FOUND | StatusCode::GONE => self.reader_frame_not_found(),
            StatusCode::UNPROCESSABLE_ENTITY => self.reader_frame_unreadable(),
            StatusCode::PAYLOAD_TOO_LARGE => self.reader_frame_too_large(),
            StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => {
                self.reader_frame_busy()
            }
            StatusCode::UNAUTHORIZED => self.reader_frame_session_expired(),
            StatusCode::FORBIDDEN => self.reader_frame_link_expired(),
            status if status.is_server_error() => self.reader_frame_server_error(),
            _ => self.reader_frame_invalid_address(),
        }
    }

    pub fn message_locale(&self) -> domain::MessageLocale {
        match self {
            Self::Fr => domain::MessageLocale::French,
            Self::En => domain::MessageLocale::English,
        }
    }

    pub fn island_lang(&self) -> islands::Lang {
        match self {
            Self::Fr => islands::Lang::Fr,
            Self::En => islands::Lang::En,
        }
    }

    pub fn login_too_many_attempts(&self, retry_after_minutes: u64) -> String {
        self.text_with(
            "login_too_many_attempts",
            &[("minutes", retry_after_minutes.into())],
        )
    }

    pub fn pdf_page_alt(&self, page: usize, total: usize) -> String {
        self.text_with(
            "pdf_page_alt",
            &[("page", page.into()), ("total", total.into())],
        )
    }

    pub fn page_out_of_range_desc(&self, page: u32, page_count: u32) -> String {
        self.text_with(
            "page_out_of_range_desc",
            &[("page", page.into()), ("page_count", page_count.into())],
        )
    }

    pub fn opds_feed_labels(&self) -> application::OpdsFeedLabels {
        application::OpdsFeedLabels {
            catalog_title: self.opds_feed_catalog_title(),
            all_books: self.opds_feed_all_books(),
            all_books_summary: self.opds_feed_all_books_summary(),
            recent: self.opds_feed_recent(),
            recent_summary: self.opds_feed_recent_summary(),
            search: self.opds_feed_search(),
            search_results_prefix: self.opds_feed_search_results_prefix(),
            home: self.opds_feed_home(),
            shelves: self.opds_feed_shelves(),
            shelves_summary: self.opds_feed_shelves_summary(),
            book_count_prefix: self.opds_feed_book_count_prefix(),
            authors: self.opds_feed_authors(),
            authors_summary: self.opds_feed_authors_summary(),
            series: self.opds_feed_series(),
            series_summary: self.opds_feed_series_summary(),
        }
    }

    pub fn format_only_aria(&self, format: &str) -> String {
        self.text_with("format_only_aria", &[("format", format.to_string().into())])
    }

    pub fn smtp_test_sent(&self, recipient: &str) -> String {
        self.text_with(
            "smtp_test_sent",
            &[("recipient", recipient.to_string().into())],
        )
    }

    pub fn download_book_in_format(&self, title: &str, format: &str) -> String {
        self.text_with(
            "download_book_in_format",
            &[
                ("title", title.to_string().into()),
                ("format", format.to_string().into()),
            ],
        )
    }

    pub fn error_page_heading(
        &self,
        problem: crate::components::error_page::PageProblem,
    ) -> &'static str {
        use crate::components::error_page::PageProblem;
        match problem {
            PageProblem::InvalidAddress => self.error_page_heading_invalid_address(),
            PageProblem::Forbidden => self.error_page_heading_forbidden(),
            PageProblem::NotFound => self.error_page_heading_not_found(),
            PageProblem::TooLarge => self.error_page_heading_too_large(),
            PageProblem::Unreadable => self.error_page_heading_unreadable(),
            PageProblem::Busy => self.error_page_heading_busy(),
            PageProblem::ServerFault => self.error_page_heading_server_fault(),
        }
    }

    pub fn error_page_detail(
        &self,
        problem: crate::components::error_page::PageProblem,
    ) -> &'static str {
        use crate::components::error_page::PageProblem;
        match problem {
            PageProblem::InvalidAddress => self.error_page_detail_invalid_address(),
            PageProblem::Forbidden => self.error_page_detail_forbidden(),
            PageProblem::NotFound => self.error_page_detail_not_found(),
            PageProblem::TooLarge => self.error_page_detail_too_large(),
            PageProblem::Unreadable => self.error_page_detail_unreadable(),
            PageProblem::Busy => self.error_page_detail_busy(),
            PageProblem::ServerFault => self.error_page_detail_server_fault(),
        }
    }

    pub fn error_page_status(&self, code: u16) -> String {
        self.text_with("error_page_status", &[("code", code.into())])
    }
}

#[axum::async_trait]
impl<S> FromRequestParts<S> for Language
where
    S: Send + Sync,
{
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if let Some(query) = parts.uri.query() {
            for pair in query.split('&') {
                if let Some(val) = pair.strip_prefix("lang=") {
                    if let Some(lang) = Language::from_code(val) {
                        return Ok(lang);
                    }
                }
            }
        }

        if let Some(cookie_header) = parts.headers.get(COOKIE).and_then(|h| h.to_str().ok()) {
            for cookie in cookie_header.split(';') {
                let cookie = cookie.trim();
                if let Some(val) = cookie.strip_prefix("foxing_lang=") {
                    if let Some(lang) = Language::from_code(val) {
                        return Ok(lang);
                    }
                }
            }
        }

        if let Some(accept) = parts
            .headers
            .get(ACCEPT_LANGUAGE)
            .and_then(|h| h.to_str().ok())
        {
            return Ok(Self::preferred_in(accept));
        }

        Ok(Self::default())
    }
}

impl Language {
    pub fn filter_label(&self, filter: ScopeFilter) -> &'static str {
        match filter {
            ScopeFilter::Author => self.filter_author(),
            ScopeFilter::Series => self.filter_series(),
            ScopeFilter::Tag => self.filter_tag(),
            ScopeFilter::Language => self.filter_language(),
            ScopeFilter::Publisher => self.filter_publisher(),
            ScopeFilter::Shelf => self.filter_shelf(),
        }
    }

    pub fn shelf_group(&self, shared: bool) -> &'static str {
        if shared {
            self.shelf_group_shared()
        } else {
            self.shelf_group_mine()
        }
    }

    pub fn remove_filter_aria(&self, value: &str) -> String {
        self.text_with("remove_filter_aria", &[("value", value.to_string().into())])
    }

    pub fn role_name(&self, role: domain::UserRole) -> &'static str {
        match role {
            domain::UserRole::Admin => self.role_admin(),
            domain::UserRole::Member => self.role_member(),
        }
    }

    pub fn users_new_password_label(&self, username: &str) -> String {
        self.text_with(
            "users_new_password_label",
            &[("username", username.to_string().into())],
        )
    }

    pub fn users_delete_confirm(&self, username: &str) -> String {
        self.text_with(
            "users_delete_confirm",
            &[("username", username.to_string().into())],
        )
    }

    pub fn users_notice(&self, status: &str) -> Option<&'static str> {
        match status {
            "created" => Some(self.users_notice_created()),
            "role" => Some(self.users_notice_role()),
            "password" => Some(self.users_notice_password()),
            "deleted" => Some(self.users_notice_deleted()),
            _ => None,
        }
    }

    pub fn app_password_issued(&self, label: &str) -> String {
        self.text_with(
            "app_password_issued",
            &[("label", label.to_string().into())],
        )
    }

    pub fn app_passwords_koreader_sync(&self) -> String {
        self.text_with(
            "app_passwords_koreader_sync",
            &[("path", KOSYNC_PATH.into())],
        )
    }

    pub fn app_password_issued_hint(&self, username: &str) -> String {
        self.text_with(
            "app_password_issued_hint",
            &[("username", username.to_string().into())],
        )
    }

    pub fn hardcover_connected_as(&self, username: &str) -> String {
        self.text_with(
            "hardcover_connected_as",
            &[("username", username.to_string().into())],
        )
    }

    pub fn date(&self, at: DateTime<Utc>) -> String {
        at.format_localized(self.date_format_day(), self.chrono_locale())
            .to_string()
    }

    pub fn date_time(&self, at: DateTime<Utc>) -> String {
        at.format_localized(self.date_format_day_time(), self.chrono_locale())
            .to_string()
    }

    fn chrono_locale(&self) -> Locale {
        match self {
            Self::Fr => Locale::fr_FR,
            Self::En => Locale::en_US,
        }
    }

    pub fn hardcover_last_sync(&self, report: &domain::HardcoverSyncReport) -> String {
        let date = report.at.map(|at| self.date_time(at)).unwrap_or_default();
        self.text_with(
            "hardcover_last_sync",
            &[
                ("date", date.into()),
                ("received", report.received.into()),
                ("sent", report.sent.into()),
                ("without_isbn", report.without_isbn.into()),
                ("not_found", report.not_found.into()),
            ],
        )
    }

    pub fn app_password_revoke_confirm(&self, label: &str) -> String {
        self.text_with(
            "app_password_revoke_confirm",
            &[("label", label.to_string().into())],
        )
    }
}

fluent_templates::static_loader! {
    static LOCALES = {
        locales: "./locales",
        fallback_language: "en",
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

impl Language {
    pub const ALL: [Self; 2] = [Self::Fr, Self::En];

    fn identifier(&self) -> LanguageIdentifier {
        match self {
            Self::Fr => langid!("fr"),
            Self::En => langid!("en"),
        }
    }

    fn position(&self) -> usize {
        match self {
            Self::Fr => 0,
            Self::En => 1,
        }
    }

    pub fn text(&self, key: &str) -> String {
        LOCALES
            .try_lookup(&self.identifier(), key)
            .unwrap_or_else(|| key.to_string())
    }

    pub fn text_with(&self, key: &str, args: &[(&'static str, FluentValue<'static>)]) -> String {
        let args: HashMap<Cow<'static, str>, FluentValue<'static>> = args
            .iter()
            .map(|(name, value)| (Cow::Borrowed(*name), value.clone()))
            .collect();
        LOCALES
            .try_lookup_with_args(&self.identifier(), key, &args)
            .unwrap_or_else(|| key.to_string())
    }

    pub fn preferred_in(accept_language: &str) -> Self {
        let requested: Vec<LanguageIdentifier> = accept_language::parse(accept_language)
            .iter()
            .filter_map(|tag| tag.parse().ok())
            .collect();
        let available = Self::ALL.map(|language| language.identifier());
        let fallback = Self::default().identifier();
        negotiate_languages(
            &requested,
            &available,
            Some(&fallback),
            NegotiationStrategy::Lookup,
        )
        .first()
        .and_then(|chosen| Self::from_code(&chosen.to_string()))
        .unwrap_or_default()
    }

    pub fn has_text(&self, key: &str) -> bool {
        LOCALES.try_lookup(&self.identifier(), key).is_some()
    }
}

macro_rules! texts {
    ($($name:ident),* $(,)?) => {
        impl Language {
            $(
                pub fn $name(&self) -> &'static str {
                    static TEXT: LazyLock<[String; 2]> =
                        LazyLock::new(|| Language::ALL.map(|language| language.text(stringify!($name))));
                    TEXT[self.position()].as_str()
                }
            )*
        }

        pub const TEXT_KEYS: &[&str] = &[$(stringify!($name)),*];
    };
}

texts! {
    date_format_day,
    date_format_day_time,
    filter_author,
    filter_series,
    filter_tag,
    filter_language,
    filter_publisher,
    filter_shelf,
    active_filters,
    sort_series_index,
    shelf_label,
    shelf_choice,
    all_shelves,
    shelf_group_shared,
    shelf_group_mine,
    import_stat_updated,
    opds_feed_shelves,
    opds_feed_shelves_summary,
    opds_feed_book_count_prefix,
    opds_feed_authors,
    opds_feed_authors_summary,
    opds_feed_series,
    opds_feed_series_summary,
    form_incomplete,
    opds_method_browser_title,
    account_passwords_differ,
    error_page_home,
    catalog_notice_book_deleted,
    error_page_heading_invalid_address,
    error_page_heading_forbidden,
    error_page_heading_not_found,
    error_page_heading_too_large,
    error_page_heading_unreadable,
    error_page_heading_busy,
    error_page_heading_server_fault,
    error_page_detail_invalid_address,
    error_page_detail_forbidden,
    error_page_detail_not_found,
    error_page_detail_too_large,
    error_page_detail_unreadable,
    error_page_detail_busy,
    error_page_detail_server_fault,
    role_admin,
    role_member,
    import_failed_path_import_disabled,
    import_failed_outside_import_root,
    import_failed_not_found,
    import_failed_not_a_calibre_library,
    import_failed_too_large,
    import_failed_refused,
    upload_duplicate,
    upload_unreadable,
    upload_unsupported,
    upload_invalid,
    reader_frame_not_found,
    reader_frame_unreadable,
    reader_frame_too_large,
    reader_frame_busy,
    reader_frame_session_expired,
    reader_frame_link_expired,
    reader_frame_server_error,
    reader_frame_invalid_address,
    users_notice_created,
    users_notice_role,
    users_notice_password,
    users_notice_deleted,
    opds_feed_catalog_title,
    opds_feed_all_books,
    opds_feed_all_books_summary,
    opds_feed_recent,
    opds_feed_recent_summary,
    opds_feed_search,
    opds_feed_search_results_prefix,
    opds_feed_home,
    as_str,
    toggle_label,
    form_rejected,
    smtp_port_invalid,
    switch_language_aria,
    badge,
    brand,
    theme,
    reader_frame_hint,
    settings,
    login,
    filter_all,
    sort_recent,
    sort_title_asc,
    sort_title_desc,
    sort_author_asc,
    read,
    smtp_password_keep_hint,
    login_form_incomplete,
    login_invalid_credentials,
    login_busy,
    pdf_open_original,
    download,
    send_to_device,
    edit,
    save,
    close,
    delete,
    empty_library_title,
    empty_library_desc,
    page_out_of_range_title,
    skip_to_pager,
    skip_to_content,
    page_out_of_range_back,
    empty_search_title,
    empty_search_desc_prefix,
    empty_search_desc_suffix,
    reset_search,
    tab_devices,
    tab_smtp,
    tab_plugins,
    tab_import,
    devices_title,
    devices_desc,
    device_name,
    device_email,
    device_type,
    add_device_btn,
    empty_devices_title,
    empty_devices_desc,
    smtp_title,
    smtp_quick_help,
    smtp_gmail_tip,
    smtp_amazon_tip,
    smtp_host,
    smtp_port,
    smtp_encryption,
    smtp_encryption_none,
    smtp_address_example,
    smtp_username,
    smtp_password,
    smtp_sender_email,
    smtp_sender_name,
    smtp_save_btn,
    smtp_test_title,
    smtp_test_recipient,
    smtp_test_btn,
    smtp_saved_alert,
    picker_title,
    picker_custom,
    picker_manage,
    picker_send_btn,
    picker_sending,
    picker_sent,
    reader_back,
    nav_ereader,
    brand_home_aria,
    main_navigation_aria,
    ereader_kindle,
    filter_format,
    sort_by,
    filter_format_label,
    sort_by_label,
    footer_opds_catalog,
    plugins_upload_title,
    plugins_upload_disabled,
    plugins_upload_desc,
    plugins_upload_btn,
    plugins_delete_btn,
    plugins_delete_confirm,
    plugins_success_installed,
    plugins_success_deleted,
    plugins_empty_notice,
    upload_failed,
    upload_reason_duplicate,
    upload_reason_unreadable,
    upload_reason_unsupported,
    upload_reason_invalid,
    upload_reason_unusable_metadata,
    upload_reason_failed,
    plugins_secret_stored,
    plugins_secret_clear,
    import_title,
    import_desc,
    import_tab_path,
    import_tab_upload,
    import_path_label,
    import_path_placeholder,
    import_path_help,
    import_btn_path,
    import_file_label,
    import_btn_file,
    import_results_title,
    import_stat_books,
    import_stat_authors,
    import_stat_files,
    import_stat_skipped,
    import_stat_errors,
    import_status_working,
    import_status_success,
    import_status_error,
    import_no_errors,
    opds_portal_page_title,
    opds_kindle_guide_title,
    opds_kindle_guide_intro,
    opds_step_open_browser_prefix,
    opds_step_open_browser_emphasis,
    opds_step_open_browser_suffix,
    opds_step_type_address,
    opds_step_download_prefix,
    opds_step_download_suffix,
    opds_method_email_title,
    opds_method_email_prefix,
    opds_method_email_middle,
    kindle_address_example,
    opds_method_email_suffix,
    opds_feed_title,
    opds_feed_intro,
    opds_feed_url_aria,
    opds_copy_feed_url,
    opds_raw_feed_hint,
    opds_raw_feed,
    opds_feed_url_copied,
    opds_available_books_title,
    opds_available_books_intro,
    device_already_registered,
    devices_page_title,
    tab_users,
    users_page_title,
    users_list_title,
    users_add_title,
    users_add_btn,
    users_add_hint,
    username_label,
    password_label,
    role_label,
    role_hint,
    users_you,
    users_created_on,
    users_change_role_btn,
    users_reset_password_btn,
    users_own_account_link,
    users_username_taken,
    users_username_rules,
    password_rules,
    users_last_admin,
    users_gone,
    users_own_account_refused,
    account_page_title,
    account_opds_note,
    app_passwords_title,
    app_passwords_intro,
    app_passwords_empty,
    app_password_label,
    app_password_label_placeholder,
    app_password_create_btn,
    app_password_last_used,
    app_password_never_used,
    app_password_revoke,
    app_password_revoked,
    app_password_label_rules,
    app_password_limit_reached,
    app_password_gone,
    hardcover_title,
    hardcover_intro,
    hardcover_connect_btn,
    hardcover_code_intro,
    hardcover_code_wait,
    hardcover_cancel_btn,
    hardcover_never_synced,
    hardcover_sync_interrupted,
    hardcover_sync_btn,
    hardcover_disconnect_btn,
    hardcover_link_failed,
    hardcover_synced,
    hardcover_sync_error,
    hardcover_disconnected,
    account_change_password_title,
    account_current_password,
    account_new_password,
    account_confirm_password,
    account_change_password_btn,
    account_change_password_hint,
    account_password_changed,
    account_wrong_password,
}
