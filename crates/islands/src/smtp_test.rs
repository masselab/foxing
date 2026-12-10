use crate::browser::{alert, field_value, focus_element};
use crate::http::{post_json_explaining_failure, Failure};
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct SmtpOverride {
    host: String,
    port: u16,
    encryption: String,
    username: String,
    password: String,
    sender_email: String,
    sender_name: Option<String>,
}

#[derive(Serialize)]
struct SmtpTestRequest {
    test_recipient: String,
    override_config: SmtpOverride,
}

#[derive(Deserialize)]
struct SmtpTestResponse {
    message: Option<String>,
}

#[derive(Clone)]
enum TestOutcome {
    Running,
    Success(String),
    Failure(String),
}

fn form_override() -> Option<SmtpOverride> {
    let sender_name = field_value("smtp_sender_name").trim().to_string();
    Some(SmtpOverride {
        host: field_value("smtp_host").trim().to_string(),
        port: field_value("smtp_port").trim().parse().ok()?,
        encryption: field_value("smtp_encryption"),
        username: field_value("smtp_username").trim().to_string(),
        password: field_value("smtp_password"),
        sender_email: field_value("smtp_sender_email").trim().to_string(),
        sender_name: (!sender_name.is_empty()).then_some(sender_name),
    })
}

#[island]
pub fn SmtpTestPanel(
    lang: Lang,
    subtitle: String,
    recipient_label: String,
    button_label: String,
) -> impl IntoView {
    let recipient = RwSignal::new(String::new());
    let outcome = RwSignal::new(None::<TestOutcome>);

    let run_test = move |_| {
        if matches!(outcome.get_untracked(), Some(TestOutcome::Running)) {
            return;
        }
        let typed = recipient.get_untracked().trim().to_string();
        let target = if typed.is_empty() {
            field_value("smtp_sender_email").trim().to_string()
        } else {
            typed
        };
        if target.is_empty() {
            alert(lang.pick(
                "Veuillez saisir une adresse e-mail destinataire pour le test.",
                "Please enter a recipient email address for the test.",
            ));
            focus_element("test_recipient_input");
            return;
        }
        let Some(override_config) = form_override() else {
            alert(lang.pick(
                "Le port SMTP doit être un nombre entre 1 et 65535.",
                "The SMTP port must be a number between 1 and 65535.",
            ));
            focus_element("smtp_port");
            return;
        };
        let request = SmtpTestRequest {
            override_config,
            test_recipient: target,
        };
        outcome.set(Some(TestOutcome::Running));
        spawn_local(async move {
            let failure = lang.pick("Erreur lors du test SMTP", "SMTP test failed");
            match post_json_explaining_failure::<_, SmtpTestResponse>(
                "/api/settings/smtp/test",
                &request,
                failure,
            )
            .await
            {
                Ok(response) => {
                    let message = response
                        .message
                        .filter(|text| !text.is_empty())
                        .unwrap_or_else(|| {
                            lang.pick("Connexion SMTP réussie.", "SMTP connection successful.")
                                .to_string()
                        });
                    outcome.set(Some(TestOutcome::Success(message)));
                }
                Err(refused) => outcome.set(Some(TestOutcome::Failure(smtp_failure_text(
                    lang, &refused, failure,
                )))),
            }
        });
    };

    let running = move || matches!(outcome.get(), Some(TestOutcome::Running));
    let button_text = move || {
        if running() {
            lang.pick("Envoi en cours…", "Sending…").to_string()
        } else {
            button_label.to_string()
        }
    };
    let status_class = move || match outcome.get() {
        None => "test-status",
        Some(TestOutcome::Running) => "test-status is-visible status-info",
        Some(TestOutcome::Success(_)) => "test-status is-visible status-success",
        Some(TestOutcome::Failure(_)) => "test-status is-visible status-danger",
    };
    let status_body = move || {
        match outcome.get() {
        None => ().into_any(),
        Some(TestOutcome::Running) => {
            view! { <span>{lang.pick("Connexion SMTP en cours…", "Connecting to the SMTP server…")}</span> }.into_any()
        }
        Some(TestOutcome::Success(message)) => view! {
            <span><Icon name=IconName::Check /><strong>{lang.pick("Succès !", "Success!")}</strong>{format!(" {message}")}</span>
        }
        .into_any(),
        Some(TestOutcome::Failure(message)) => view! {
            <span><Icon name=IconName::Warning /><strong>{lang.pick("Échec :", "Failed:")}</strong>{format!(" {message}")}</span>
        }
        .into_any(),
    }
    };

    view! {
        <div class="test-panel">
            <p class="test-subtitle">{subtitle}</p>
            <div class="test-row">
                <div class="form-group test-input">
                    <label for="test_recipient_input">{recipient_label}</label>
                    <input
                        type="email"
                        id="test_recipient_input"
                        class="form-control"
                        placeholder=lang.pick("destinataire@example.com", "recipient@example.com")
                        prop:value=move || recipient.get()
                        on:input=move |ev| recipient.set(event_target_value(&ev))
                    />
                </div>
                <div>
                    <button
                        type="button"
                        id="btn-run-smtp-test"
                        class="btn btn-secondary"
                        prop:disabled=running
                        on:click=run_test
                    >
                        <Icon name=IconName::Mail />
                        {button_text}
                    </button>
                </div>
            </div>
            <div id="smtp-test-result" class=status_class role="alert">
                {status_body}
            </div>
        </div>
    }
}

const BAD_GATEWAY: u16 = 502;

fn smtp_failure_text(lang: Lang, refused: &Failure, fallback: &str) -> String {
    let reason = refused
        .reason(lang)
        .unwrap_or_else(|| format!("{fallback}."));
    if refused.status == Some(BAD_GATEWAY) {
        format!(
            "{reason} {} {}",
            lang.pick("Réponse du serveur :", "Server reply:"),
            refused.message
        )
    } else {
        reason
    }
}
