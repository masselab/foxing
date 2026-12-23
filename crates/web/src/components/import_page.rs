use crate::components::page_shell::PageShell;
use crate::components::settings_header::{SettingsFrame, SettingsTab};
use crate::i18n::Language;
use domain::CalibreImportReport;
use islands::{FilePicker, Icon, IconName};
use leptos::prelude::*;

#[component]
pub fn ImportPage(
    lang: Language,
    status: Option<String>,
    error_msg: Option<String>,
    report: Option<CalibreImportReport>,
    #[prop(default = "/settings/import".to_string())] return_to: String,
) -> impl IntoView {
    let brand_title = lang.import_title();

    let notification_view = if let Some(ref err) = error_msg {
        Some(
            view! {
                <div class="alert alert-error" role="alert">
                    <Icon name=IconName::Warning />
                    <span>{err.clone()}</span>
                </div>
            }
            .into_any(),
        )
    } else {
        match status.as_deref() {
            Some("success") => Some(
                view! {
                    <div class="alert alert-success" role="alert">
                        <Icon name=IconName::Check />
                        <span>{lang.import_status_success().to_string()}</span>
                    </div>
                }
                .into_any(),
            ),
            Some("error") => Some(
                view! {
                    <div class="alert alert-error" role="alert">
                        <Icon name=IconName::Warning />
                        <span>{lang.import_status_error().to_string()}</span>
                    </div>
                }
                .into_any(),
            ),
            _ => None,
        }
    };

    let report_view = report.map(|rep| {
        let error_items = rep
            .errors
            .into_iter()
            .chain(rep.warnings)
            .map(|err| {
                view! {
                    <li class="error-item">{err}</li>
                }
            })
            .collect::<Vec<_>>();

        let errors_section = if error_items.is_empty() {
            view! {
                <div class="notice-box notice-success">
                    <span>{lang.import_no_errors()}</span>
                </div>
            }
            .into_any()
        } else {
            view! {
                <div class="notice-box notice-warning">
                    <h4 class="notice-title">
                        <Icon name=IconName::Warning />
                        {lang.import_stat_errors()}
                    </h4>
                    <ul class="error-list">
                        {error_items}
                    </ul>
                </div>
            }
            .into_any()
        };

        view! {
            <section class="section-card report-card">
                <h2 class="section-title">
                    {lang.import_results_title()}
                </h2>

                <div class="stats-grid">
                    <div class="stat-card">
                        <span class="stat-number">{rep.books_imported}</span>
                        <span class="stat-label">{lang.import_stat_books()}</span>
                    </div>
                    <div class="stat-card">
                        <span class="stat-number">{rep.books_updated}</span>
                        <span class="stat-label">{lang.import_stat_updated()}</span>
                    </div>
                    <div class="stat-card">
                        <span class="stat-number">{rep.authors_imported}</span>
                        <span class="stat-label">{lang.import_stat_authors()}</span>
                    </div>
                    <div class="stat-card">
                        <span class="stat-number">{rep.files_imported}</span>
                        <span class="stat-label">{lang.import_stat_files()}</span>
                    </div>
                    <div class="stat-card">
                        <span class="stat-number">{rep.books_skipped}</span>
                        <span class="stat-label">{lang.import_stat_skipped()}</span>
                    </div>
                </div>

                {errors_section}
            </section>
        }
    });

    view! {
        <PageShell lang=lang title=format!("{brand_title} • {}", lang.settings()) body_class="import-page">
                <SettingsFrame lang=lang active=SettingsTab::Import return_to=return_to >

                    <main id="main" tabindex="-1" class="page-main">
                        {notification_view}
                        {report_view}

                        <section class="section-card">
                            <h2 class="section-title">
                                {lang.import_tab_path()}
                            </h2>
                            <p class="section-desc">{lang.import_desc()}</p>

                            <form action="/api/import/calibre/path" method="post" class="import-form">
                                <div class="form-group">
                                    <label for="import-path">{lang.import_path_label()}</label>
                                    <input
                                        type="text"
                                        id="import-path"
                                        name="path"
                                        required
                                        placeholder={lang.import_path_placeholder()}
                                        class="form-control"
                                    />
                                    <p class="help-text">{lang.import_path_help()}</p>
                                </div>

                                <div class="form-submit-row">
                                    <button type="submit" class="btn btn-primary">
                                        <span>{lang.import_btn_path()}</span>
                                    </button>
                                </div>
                            </form>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <Icon name=IconName::Package />
                                {lang.import_tab_upload()}
                            </h2>
                            <p class="section-desc">{lang.import_file_label()}</p>

                            <form action="/api/import/calibre/upload" method="post" enctype="multipart/form-data" class="import-form">
                                <div class="form-group">
                                    <FilePicker
                                        lang=lang.island_lang()
                                        input_id="import-file".to_string()
                                        name="file".to_string()
                                        accept=".db,.zip".to_string()
                                    />
                                </div>

                                <div class="form-submit-row">
                                    <button type="submit" class="btn btn-primary">
                                        <Icon name=IconName::Upload />
                                        <span>{lang.import_btn_file()}</span>
                                    </button>
                                </div>
                            </form>
                        </section>
                    </main>
                </SettingsFrame>
        </PageShell>
    }
}
