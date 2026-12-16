use crate::components::form_notice::{ErrorNotice, SuccessNotice};
use crate::i18n::Language;
use domain::{AppPassword, APP_PASSWORD_LABEL_MAX_CHARS};
use islands::{DeleteButton, Icon, IconName};
use leptos::prelude::*;

pub const ACCOUNT_APP_PASSWORDS_PATH: &str = "/account/app-passwords";
const APP_PASSWORD_ERROR_ID: &str = "app-password-error";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssuedSecret {
    pub label: String,
    pub secret: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppPasswordsPanel {
    pub entries: Vec<AppPassword>,
    pub issued: Option<IssuedSecret>,
    pub error: Option<String>,
    pub revoked: bool,
}

impl AppPasswordsPanel {
    pub fn listing(entries: Vec<AppPassword>) -> Self {
        Self {
            entries,
            ..Self::default()
        }
    }
}

#[component]
fn AppPasswordCard(entry: AppPassword, lang: Language) -> impl IntoView {
    let created = format!(
        "{}{}",
        lang.users_created_on(),
        entry.created_at.format("%d/%m/%Y")
    );
    let last_used = match entry.last_used_at {
        Some(at) => format!("{}{}", lang.app_password_last_used(), at.format("%d/%m/%Y")),
        None => lang.app_password_never_used().to_string(),
    };
    let revoke_confirm = lang.app_password_revoke_confirm(&entry.label);
    let revoke_label = format!("{} {}", lang.app_password_revoke(), entry.label);
    view! {
        <div class="device-card" data-app-password-id=entry.id.to_string()>
            <div class="device-card-header">
                <div class="device-title-row">
                    <h3 class="device-name">{entry.label.clone()}</h3>
                </div>
                <span class="device-date">{created}</span>
                <span class="device-date">{last_used}</span>
            </div>
            <form action=format!("{ACCOUNT_APP_PASSWORDS_PATH}/{}/delete", entry.id) method="post" class="device-actions">
                <DeleteButton
                    message=revoke_confirm
                    label=lang.app_password_revoke().to_string()
                    class="btn btn-danger btn-sm".to_string()
                    aria_label=Some(revoke_label)
                />
            </form>
        </div>
    }
}

#[component]
pub fn AppPasswordsSection(
    panel: AppPasswordsPanel,
    username: String,
    lang: Language,
) -> impl IntoView {
    let has_error = panel.error.is_some();
    let listing = if panel.entries.is_empty() {
        view! { <p class="field-desc">{lang.app_passwords_empty()}</p> }.into_any()
    } else {
        let cards = panel
            .entries
            .into_iter()
            .map(|entry| view! { <AppPasswordCard entry=entry lang=lang /> })
            .collect_view();
        view! { <div class="devices-grid users-grid">{cards}</div> }.into_any()
    };
    let issued = panel.issued.map(|issued| {
        view! {
            <div class="alert alert-success app-password-issued" role="status">
                <Icon name=IconName::Check />
                <div class="app-password-issued-body">
                    <p>{lang.app_password_issued(&issued.label)}</p>
                    <code class="app-password-secret">{issued.secret}</code>
                    <p class="field-desc">{lang.app_password_issued_hint(&username)}</p>
                </div>
            </div>
        }
    });

    view! {
        <section class="section-card" id="app-passwords">
            <h2 class="section-title">
                <Icon name=IconName::Ereader />
                {lang.app_passwords_title()}
            </h2>
            <p class="field-desc">{lang.app_passwords_intro()}</p>
            <p class="field-desc">{lang.app_passwords_koreader_sync()}</p>
            {issued}
            {panel.revoked.then(|| view! { <SuccessNotice message=lang.app_password_revoked().to_string() /> })}
            {panel.error.map(|message| view! { <ErrorNotice message=message id=APP_PASSWORD_ERROR_ID /> })}
            {listing}
            <form action=ACCOUNT_APP_PASSWORDS_PATH method="post" class="app-password-form">
                <div class="form-group">
                    <label for="app-password-label">{lang.app_password_label()}</label>
                    <input
                        type="text"
                        id="app-password-label"
                        name="label"
                        required
                        maxlength=APP_PASSWORD_LABEL_MAX_CHARS.to_string()
                        autocomplete="off"
                        placeholder=lang.app_password_label_placeholder()
                        aria-invalid=has_error.then_some("true")
                        aria-describedby=has_error.then_some(APP_PASSWORD_ERROR_ID)
                        autofocus=has_error
                        class="form-control"
                    />
                </div>
                <button type="submit" class="btn btn-primary user-form-submit">
                    <Icon name=IconName::Add />
                    {lang.app_password_create_btn()}
                </button>
            </form>
        </section>
    }
}
