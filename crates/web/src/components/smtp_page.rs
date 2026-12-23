use crate::components::form_notice::{ErrorNotice, FieldMarks, FormRefusal, FORM_ERROR_ID};
use crate::components::page_shell::PageShell;
use crate::components::settings_header::{SettingsFrame, SettingsTab};
use crate::i18n::Language;
use domain::{SmtpConfig, SmtpEncryption};
use islands::{Icon, IconName, SmtpTestPanel};
use leptos::prelude::*;
use std::str::FromStr;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmtpDraft {
    pub host: String,
    pub port: String,
    pub username: String,
    pub encryption: String,
    pub sender_email: String,
    pub sender_name: Option<String>,
}

struct SmtpFormValues {
    host: String,
    port: String,
    username: String,
    encryption: Option<SmtpEncryption>,
    sender_email: String,
    sender_name: String,
}

impl SmtpFormValues {
    fn from_config(config: Option<&SmtpConfig>) -> Self {
        Self {
            host: config
                .map(|c| c.host.clone())
                .unwrap_or_else(|| "smtp.gmail.com".to_string()),
            port: config
                .map(|c| c.port.to_string())
                .unwrap_or_else(|| "587".to_string()),
            username: config.map(|c| c.username.clone()).unwrap_or_default(),
            encryption: Some(
                config
                    .map(|c| c.encryption)
                    .unwrap_or(SmtpEncryption::StartTls),
            ),
            sender_email: config
                .map(|c| c.sender_email.to_string())
                .unwrap_or_default(),
            sender_name: config
                .and_then(|c| c.sender_name.clone())
                .unwrap_or_else(|| "Foxing".to_string()),
        }
    }

    fn from_draft(draft: SmtpDraft) -> Self {
        Self {
            host: draft.host,
            port: draft.port,
            username: draft.username,
            encryption: SmtpEncryption::from_str(&draft.encryption).ok(),
            sender_email: draft.sender_email,
            sender_name: draft.sender_name.unwrap_or_default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmtpField {
    Host,
    Port,
    Encryption,
    Username,
    Password,
    SenderEmail,
}

#[component]
pub fn SmtpPage(
    config: Option<SmtpConfig>,
    saved: bool,
    #[prop(default = Language::default())] lang: Language,
    #[prop(default = "/settings/smtp".to_string())] return_to: String,
    #[prop(default = None)] error: Option<FormRefusal<SmtpField>>,
    #[prop(default = None)] draft: Option<SmtpDraft>,
) -> impl IntoView {
    let has_stored_password = config.is_some();
    let marks = |field| -> FieldMarks { FormRefusal::marks(error.as_ref(), field, FORM_ERROR_ID) };
    let host_marks = marks(SmtpField::Host);
    let port_marks = marks(SmtpField::Port);
    let encryption_marks = marks(SmtpField::Encryption);
    let username_marks = marks(SmtpField::Username);
    let password_marks = marks(SmtpField::Password);
    let sender_email_marks = marks(SmtpField::SenderEmail);
    let SmtpFormValues {
        host: host_val,
        port: port_val,
        username: username_val,
        encryption: encryption_val,
        sender_email: sender_email_val,
        sender_name: sender_name_val,
    } = match draft {
        Some(draft) => SmtpFormValues::from_draft(draft),
        None => SmtpFormValues::from_config(config.as_ref()),
    };

    let saved_banner = if saved {
        view! {
            <div class="alert-banner alert-success" role="status">
                <Icon name=IconName::Check />
                <span>{lang.smtp_saved_alert()}</span>
            </div>
        }
        .into_any()
    } else {
        view! { <div hidden></div> }.into_any()
    };

    let starttls_selected = encryption_val == Some(SmtpEncryption::StartTls);
    let tls_selected = encryption_val == Some(SmtpEncryption::Tls);
    let none_selected = encryption_val == Some(SmtpEncryption::None);

    let guide_summary_title = if lang == Language::Fr {
        "Guide d'Authentification Gmail & Amazon Kindle"
    } else {
        "Gmail & Amazon Kindle Setup Guide"
    };

    let guide_specs_title = if lang == Language::Fr {
        "Spécifications :"
    } else {
        "Specifications:"
    };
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
        <PageShell lang=lang title=format!("{} • {}", lang.tab_smtp(), lang.settings()) body_class="smtp-page">
                <SettingsFrame lang=lang active=SettingsTab::Smtp return_to=return_to >

                    {saved_banner}
                    {error.map(|refusal| view! { <ErrorNotice message=refusal.message id=FORM_ERROR_ID /> })}

                    <details class="guide-details">
                        <summary class="guide-summary">
                            <Icon name=IconName::Info />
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

                    <main id="main" tabindex="-1" class="page-main">
                        <section class="section-card">
                            <h2 class="section-title">
                                <Icon name=IconName::Settings />
                                {lang.smtp_title()}
                            </h2>

                            <form action="/settings/smtp" method="post">
                                <div class="form-grid">
                                    <div class="form-group">
                                        <label for="smtp_host">{lang.smtp_host()}</label>
                                        <input
                                            type="text"
                                            id="smtp_host"
                                            aria-invalid=host_marks.aria_invalid()
                                            aria-describedby=host_marks.described_by()
                                            autofocus=host_marks.autofocus()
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
                                            aria-invalid=port_marks.aria_invalid()
                                            aria-describedby=port_marks.described_by()
                                            autofocus=port_marks.autofocus()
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
                                        <select
                                            id="smtp_encryption"
                                            name="encryption"
                                            class="form-control"
                                            aria-invalid=encryption_marks.aria_invalid()
                                            aria-describedby=encryption_marks.described_by()
                                            autofocus=encryption_marks.autofocus()
                                        >
                                            <option value="StartTls" selected=starttls_selected>"STARTTLS (Port 587)"</option>
                                            <option value="Tls" selected=tls_selected>"SSL / TLS (Port 465)"</option>
                                            <option value="None" selected=none_selected>{lang.smtp_encryption_none()}</option>
                                        </select>
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_username">{lang.smtp_username()}</label>
                                        <input
                                            type="text"
                                            id="smtp_username"
                                            aria-invalid=username_marks.aria_invalid()
                                            aria-describedby=username_marks.described_by()
                                            autofocus=username_marks.autofocus()
                                            name="username"
                                            value={username_val}
                                            class="form-control"
                                            required
                                            placeholder=lang.smtp_address_example()
                                        />
                                    </div>

                                    <div class="form-group">
                                        <label for="smtp_password">{lang.smtp_password()}</label>
                                        <input
                                            type="password"
                                            id="smtp_password"
                                            aria-invalid=password_marks.aria_invalid()
                                            aria-describedby=password_marks.described_by()
                                            autofocus=password_marks.autofocus()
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
                                            aria-invalid=sender_email_marks.aria_invalid()
                                            aria-describedby=sender_email_marks.described_by()
                                            autofocus=sender_email_marks.autofocus()
                                            name="sender_email"
                                            value={sender_email_val}
                                            class="form-control"
                                            required
                                            placeholder=lang.smtp_address_example()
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
                                        {lang.smtp_save_btn()}
                                    </button>
                                </div>
                            </form>
                        </section>

                        <section class="section-card">
                            <h2 class="section-title">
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
                </SettingsFrame>

        </PageShell>
    }
}
