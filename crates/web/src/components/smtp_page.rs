use crate::assets::{APP_CSS_PATH, FAVICON_PATH, ISLANDS_BOOT_PATH, THEME_INIT_PATH};
use crate::i18n::Language;
use domain::{SmtpConfig, SmtpEncryption};
use islands::SmtpTestPanel;
use crate::components::form_notice::ErrorNotice;
use crate::components::language_switch::language_switch_href;
use leptos::prelude::*;

#[component]
pub fn SmtpPage(
    config: Option<SmtpConfig>,
    saved: bool,
    #[prop(default = Language::Fr)] lang: Language,
    #[prop(default = "/settings/smtp".to_string())] return_to: String,
    #[prop(default = None)] error: Option<String>,
) -> impl IntoView {
    let host_val = config.as_ref().map(|c| c.host.clone()).unwrap_or_else(|| "smtp.gmail.com".to_string());
    let port_val = config.as_ref().map(|c| c.port.to_string()).unwrap_or_else(|| "587".to_string());
    let username_val = config.as_ref().map(|c| c.username.clone()).unwrap_or_default();
    let has_stored_password = config.is_some();
    let encryption_val = config.as_ref().map(|c| c.encryption).unwrap_or(SmtpEncryption::StartTls);
    let sender_email_val = config.as_ref().map(|c| c.sender_email.to_string()).unwrap_or_default();
    let sender_name_val = config.as_ref().and_then(|c| c.sender_name.clone()).unwrap_or_else(|| "Foxing".to_string());

    let saved_banner = if saved {
        view! {
            <div class="alert-banner alert-success" role="status">
                <span aria-hidden="true">"✅ "</span>
                <span>{lang.smtp_saved_alert()}</span>
            </div>
        }
        .into_any()
    } else {
        view! { <div hidden></div> }.into_any()
    };

    let starttls_selected = encryption_val == SmtpEncryption::StartTls;
    let tls_selected = encryption_val == SmtpEncryption::Tls;
    let none_selected = encryption_val == SmtpEncryption::None;

    let guide_summary_title = if lang == Language::Fr {
        "Guide d'Authentification Gmail & Amazon Kindle"
    } else {
        "Gmail & Amazon Kindle Setup Guide"
    };

    let guide_specs_title = if lang == Language::Fr { "Spécifications :" } else { "Specifications:" };
    let guide_specs_text = if lang == Language::Fr {
        "25 Mo (Gmail) / 50 Mo (Amazon) • Formats EPUB & PDF"
    } else {
        "25 MB (Gmail) / 50 MB (Amazon) • EPUB & PDF Formats"
    };

    let test_subtitle = if lang == Language::Fr {
        "Envoyez un e-mail de test immédiat pour valider la configuration."
    } else {
        "Send an immediate test email to validate your setup."
    };

    view! {
        <html lang={lang.as_str()}>
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>{format!("{} • {}", lang.tab_smtp(), lang.settings())}</title>
                <script src=THEME_INIT_PATH></script>
                <script type="module" src=ISLANDS_BOOT_PATH></script>
                <link rel="stylesheet" href=APP_CSS_PATH />
                <link rel="icon" type="image/svg+xml" href=FAVICON_PATH />
            </head>
            <body class="smtp-page">
                <div class="container">
                    <header class="header">
                        <h1 class="brand-title">"⚙️ " {lang.settings()}</h1>
                        <div class="header-actions">
                            <a
                                href={language_switch_href(lang, &return_to)}
                                class="btn btn-ghost"
                                title={if lang == Language::Fr { "Switch to English" } else { "Passer en Français" }}
                            >
                                <span aria-hidden="true">"🌐 "</span>
                                <span>{lang.toggle_label()}</span>
                            </a>
                            <a href="/" class="btn btn-ghost">
                                <span aria-hidden="true">"← "</span>
                                <span>{lang.reader_back()}</span>
                            </a>
                        </div>
                    </header>

                    <nav class="settings-nav-tabs" aria-label={lang.settings()}>
                        <a href="/settings/devices" class="tab-item">
                            <span aria-hidden="true">"📱 "</span>
                            <span>{lang.tab_devices()}</span>
                        </a>
                        <a href="/settings/smtp" class="tab-item active">
                            <span aria-hidden="true">"✉️ "</span>
                            <span>{lang.tab_smtp()}</span>
                        </a>
                        <a href="/settings/plugins" class="tab-item">
                            <span aria-hidden="true">"🔌 "</span>
                            <span>{lang.tab_plugins()}</span>
                        </a>
                        <a href="/settings/import" class="tab-item">
                            <span aria-hidden="true">"📚 "</span>
                            <span>{lang.tab_import()}</span>
                        </a>
                    </nav>

                    {saved_banner}
                    {error.map(|message| view! { <ErrorNotice message=message /> })}

                    <details class="guide-details">
                        <summary class="guide-summary">
                            <span aria-hidden="true">"ℹ️ "</span>
                            <span>{guide_summary_title}</span>
                            <span class="guide-summary-arrow" aria-hidden="true">"▾"</span>
                        </summary>
                        <div class="guide-content">
                            <div class="guide-col">
                                <strong>"Google / Gmail :"</strong>
                                <p>{lang.smtp_gmail_tip()}</p>
                                <a href="https://myaccount.google.com/apppasswords" target="_blank" rel="noopener noreferrer" class="guide-link">
                                    "myaccount.google.com/apppasswords ↗"
                                </a>
                            </div>
                            <div class="guide-col">
                                <strong>"Amazon Kindle :"</strong>
                                <p>{lang.smtp_amazon_tip()}</p>
                            </div>
                            <div class="guide-col">
                                <strong>{guide_specs_title}</strong>
                                <p>{guide_specs_text}</p>
                            </div>
                        </div>
                    </details>

                    <main class="page-main">
                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"⚙️ "</span>
                                {lang.smtp_title()}
                            </h2>

                            <form action="/settings/smtp" method="post">
                                <div class="form-grid">
                                    <div class="form-group">
                                        <label for="smtp_host">{lang.smtp_host()}</label>
                                        <input
                                            type="text"
                                            id="smtp_host"
                                            name="host"
                                            value={host_val}
                                            class="form-control"
                                            required
                                            placeholder="smtp.gmail.com"
                                        />
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_port">{lang.smtp_port()}</label>
                                        <input
                                            type="number"
                                            id="smtp_port"
                                            name="port"
                                            value={port_val}
                                            class="form-control"
                                            required
                                            min="1"
                                            max="65535"
                                            placeholder="587"
                                        />
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_encryption">{lang.smtp_encryption()}</label>
                                        <select id="smtp_encryption" name="encryption" class="form-control">
                                            <option value="StartTls" selected=starttls_selected>"STARTTLS (Port 587)"</option>
                                            <option value="Tls" selected=tls_selected>"SSL / TLS (Port 465)"</option>
                                            <option value="None" selected=none_selected>"None"</option>
                                        </select>
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_username">{lang.smtp_username()}</label>
                                        <input
                                            type="text"
                                            id="smtp_username"
                                            name="username"
                                            value={username_val}
                                            class="form-control"
                                            required
                                            placeholder="votre.adresse@gmail.com"
                                        />
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_password">{lang.smtp_password()}</label>
                                        <input
                                            type="password"
                                            id="smtp_password"
                                            name="password"
                                            class="form-control"
                                            required=!has_stored_password
                                            placeholder={if has_stored_password { lang.smtp_password_keep_hint() } else { "•••• •••• •••• ••••" }}
                                            autocomplete="new-password"
                                        />
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_sender_email">{lang.smtp_sender_email()}</label>
                                        <input
                                            type="email"
                                            id="smtp_sender_email"
                                            name="sender_email"
                                            value={sender_email_val}
                                            class="form-control"
                                            required
                                            placeholder="votre.adresse@gmail.com"
                                        />
                                    </div>

                                    <div class="form-group full-width">
                                        <label for="smtp_sender_name">{lang.smtp_sender_name()}</label>
                                        <input
                                            type="text"
                                            id="smtp_sender_name"
                                            name="sender_name"
                                            value={sender_name_val}
                                            class="form-control"
                                            placeholder="Foxing"
                                        />
                                    </div>
                                </div>

                                <div class="form-submit-row form-submit-row-end">
                                    <button type="submit" class="btn btn-primary btn-wide">
                                        <span aria-hidden="true">"💾 "</span>
                                        {lang.smtp_save_btn()}
                                    </button>
                                </div>
                            </form>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
                                <span aria-hidden="true">"🧪 "</span>
                                {lang.smtp_test_title()}
                            </h2>

                            <SmtpTestPanel
                                lang=lang.island_lang()
                                subtitle=test_subtitle.to_string()
                                recipient_label=lang.smtp_test_recipient().to_string()
                                button_label=lang.smtp_test_btn().to_string()
                            />
                        </section>
                    </main>
                </div>

            </body>
        </html>
    }
}
