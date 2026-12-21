use crate::browser::{alert, open_modal, store_value, stored_value};
use crate::bus::{self, FollowedDelivery};
use crate::delivery_toasts::{send_url, DeliveryStarted, SendPayload};
use crate::http::{get_json, post_json_explaining_failure};
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;

const SMTP_NOT_CONFIGURED: &str = "smtp_not_configured";
const STORAGE_KEY: &str = "foxing-device-email";
const CUSTOM_CHOICE: &str = "__custom__";

#[derive(Clone, Deserialize)]
struct DeviceEntry {
    name: String,
    email: String,
    kind: String,
}

#[derive(Clone)]
enum PickerState {
    Loading,
    Ready(Vec<DeviceEntry>),
    Failed(String),
}

#[derive(Clone)]
enum SendStatus {
    Sending(String),
    Failed(String),
    SmtpMissing,
}

fn badge_class(kind: &str) -> &'static str {
    match kind.to_lowercase().as_str() {
        "kindle" => "badge-kindle",
        "kobo" => "badge-kobo",
        _ => "badge-generic",
    }
}

fn default_selection(devices: &[DeviceEntry], last_used: &str) -> String {
    devices
        .iter()
        .find(|device| !last_used.is_empty() && device.email == last_used)
        .or_else(|| devices.first())
        .map(|device| device.email.clone())
        .unwrap_or_default()
}

#[island]
pub fn DevicePicker(lang: Lang, can_send_anywhere: bool) -> impl IntoView {
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let state = RwSignal::new(PickerState::Loading);
    let status = RwSignal::new(None::<SendStatus>);
    let file_id = RwSignal::new(String::new());
    let book_title = RwSignal::new(String::new());
    let selection = RwSignal::new(String::new());
    let custom_email = RwSignal::new(String::new());
    let one_off_email = RwSignal::new(String::new());
    let requests = bus::send_requests();

    Effect::new(move |_| {
        let Some(request) = requests.get() else {
            return;
        };
        file_id.set(request.file_id);
        book_title.set(if request.title.is_empty() {
            "Ebook".to_string()
        } else {
            request.title
        });
        state.set(PickerState::Loading);
        status.set(None);
        custom_email.set(String::new());
        if let Some(dialog) = dialog.get_untracked() {
            open_modal(&dialog);
        }
        spawn_local(async move {
            let failure = lang.pick(
                "Impossible de charger les liseuses",
                "Could not load e-readers",
            );
            match get_json::<Vec<DeviceEntry>>("/api/devices", failure).await {
                Ok(devices) => {
                    let last_used = stored_value(STORAGE_KEY).unwrap_or_default();
                    selection.set(default_selection(&devices, &last_used));
                    one_off_email.set(last_used);
                    state.set(PickerState::Ready(devices));
                }
                Err(message) => state.set(PickerState::Failed(message)),
            }
        });
    });

    let close = move || {
        if let Some(dialog) = dialog.get_untracked() {
            dialog.close();
        }
    };

    let submit = move |one_off: bool| {
        let email = if one_off {
            one_off_email.get_untracked().trim().to_string()
        } else {
            let choice = selection.get_untracked();
            if choice.is_empty() {
                alert(lang.pick(
                    "Veuillez sélectionner une liseuse",
                    "Please select an e-reader",
                ));
                return;
            }
            if choice == CUSTOM_CHOICE {
                custom_email.get_untracked().trim().to_string()
            } else {
                choice.trim().to_string()
            }
        };
        if email.is_empty() {
            alert(lang.pick(
                "Veuillez renseigner une adresse email valide",
                "Please enter a valid email address",
            ));
            return;
        }
        store_value(STORAGE_KEY, &email);
        status.set(Some(SendStatus::Sending(email.clone())));
        let target_file = file_id.get_untracked();
        let recipient = state.with_untracked(|state| match state {
            PickerState::Ready(devices) => devices
                .iter()
                .find(|device| device.email == email)
                .map(|device| device.name.clone()),
            _ => None,
        });
        spawn_local(async move {
            let failure = lang.pick("Erreur lors de l'envoi", "Error while sending");
            let payload = SendPayload {
                recipient_email: &email,
            };
            match post_json_explaining_failure::<_, DeliveryStarted>(
                &send_url(&target_file),
                &payload,
                failure,
            )
            .await
            {
                Ok(started) => {
                    status.set(None);
                    close();
                    bus::follow_delivery(FollowedDelivery {
                        delivery_id: started.delivery_id,
                        file_id: target_file,
                        book_title: book_title.get_untracked(),
                        recipient: recipient.unwrap_or_else(|| email.clone()),
                        recipient_email: email,
                    });
                }
                Err(failure) if failure.code.as_deref() == Some(SMTP_NOT_CONFIGURED) => {
                    status.set(Some(SendStatus::SmtpMissing))
                }
                Err(refused) => status.set(Some(SendStatus::Failed(
                    refused
                        .reason(lang)
                        .unwrap_or_else(|| format!("{failure}.")),
                ))),
            }
        });
    };

    let sending = move || matches!(status.get(), Some(SendStatus::Sending(_)));
    let submit_label = move |idle: &'static str| match status.get() {
        Some(SendStatus::Sending(_)) => lang.pick("Envoi en cours…", "Sending…").to_string(),
        Some(SendStatus::Failed(_) | SendStatus::SmtpMissing) => {
            lang.pick("Réessayer l'envoi", "Retry sending").to_string()
        }
        _ => idle.to_string(),
    };

    let content = move || {
        match state.get() {
        PickerState::Loading => ().into_any(),
        PickerState::Failed(message) => view! {
            <div class="picker-error">
                {format!("{} {message}", lang.pick("Erreur :", "Error:"))}
            </div>
        }
        .into_any(),
        PickerState::Ready(devices) if devices.is_empty() && !can_send_anywhere => view! {
            <div class="empty-state-card picker-empty">
                <span class="picker-empty-icon"><Icon name=IconName::Device /></span>
                <h4>
                    {lang.pick("Aucune liseuse enregistrée", "No e-reader registered")}
                </h4>
                <p id="device-picker-ask-admin">
                    {lang.pick(
                        "Demandez à un administrateur d'enregistrer votre liseuse pour pouvoir y envoyer des ebooks.",
                        "Ask an administrator to register your e-reader so you can send ebooks to it.",
                    )}
                </p>
            </div>
        }
        .into_any(),
        PickerState::Ready(devices) if devices.is_empty() => view! {
            <div class="empty-state-card picker-empty">
                <span class="picker-empty-icon"><Icon name=IconName::Device /></span>
                <h4>
                    {lang.pick("Aucune liseuse configurée", "No e-reader configured")}
                </h4>
                <p>
                    {lang.pick(
                        "Enregistrez vos liseuses dans les Paramètres pour envoyer vos ebooks d'un simple clic.",
                        "Save your e-readers in Settings to send ebooks with one click.",
                    )}
                </p>
                <a href="/settings/devices" class="btn btn-primary picker-empty-cta">
                    <Icon name=IconName::Settings />
                    {lang.pick("Configurer mes liseuses", "Configure e-readers")}
                </a>
                <div class="picker-one-off">
                    <label for="one-off-device-email">
                        {lang.pick("Ou envoi ponctuel vers une adresse :", "Or one-time send to address:")}
                    </label>
                    <input
                        type="email"
                        id="one-off-device-email"
                        class="form-control"
                        placeholder=lang.pick("votre_nom@kindle.com", "your_name@kindle.com")
                        prop:value=move || one_off_email.get()
                        on:input=move |ev| one_off_email.set(event_target_value(&ev))
                    />
                    <button
                        type="button"
                        id="btn-submit-send-device"
                        class="btn btn-secondary btn-block"
                        prop:disabled=sending
                        on:click=move |_| submit(true)
                    >
                        <Icon name=IconName::Upload />
                        {move || submit_label(lang.pick("Envoyer à cette adresse", "Send to this address"))}
                    </button>
                </div>
            </div>
        }
        .into_any(),
        PickerState::Ready(devices) => {
            let options = devices
                .into_iter()
                .map(|device| {
                    let value = device.email.clone();
                    let checked_value = value.clone();
                    let badge = badge_class(&device.kind);
                    view! {
                        <label class="device-select-option">
                            <input
                                type="radio"
                                name="target_device_email"
                                value=value
                                prop:checked=move || selection.get() == checked_value
                                on:change=move |ev| selection.set(event_target_value(&ev))
                            />
                            <div class="device-select-info">
                                <div class="device-select-title-row">
                                    <span class="device-select-name">{device.name}</span>
                                    <span class=badge>{device.kind}</span>
                                </div>
                                <span class="device-select-email">{device.email}</span>
                            </div>
                        </label>
                    }
                })
                .collect_view();
            let custom_choice = can_send_anywhere.then(|| view! {
                    <label class="device-select-option">
                        <input
                            type="radio"
                            name="target_device_email"
                            value=CUSTOM_CHOICE
                            prop:checked=move || selection.get() == CUSTOM_CHOICE
                            on:change=move |ev| selection.set(event_target_value(&ev))
                        />
                        <div class="device-select-info">
                            <span class="device-select-name">
                                <Icon name=IconName::Edit />
                                {lang.pick("Autre adresse e-mail...", "Other email address...")}
                            </span>
                        </div>
                    </label>
                    <div
                        id="custom-email-wrapper"
                        class="picker-custom-email"
                        hidden=move || selection.get() != CUSTOM_CHOICE
                    >
                        <input
                            type="email"
                            id="custom-device-email-input"
                            class="form-control"
                            placeholder=lang.pick("votre_nom@kindle.com", "your_name@kindle.com")
                            prop:value=move || custom_email.get()
                            on:input=move |ev| custom_email.set(event_target_value(&ev))
                        />
                    </div>
            });
            let manage_link = can_send_anywhere.then(|| view! {
                    <a href="/settings/devices" class="btn btn-ghost btn-compact-text">
                        <Icon name=IconName::Settings />
                        {lang.pick("Gérer les liseuses", "Manage e-readers")}
                    </a>
            });
            view! {
                <div class="picker-options">
                    {options}
                    {custom_choice}
                </div>
                <div class="picker-footer">
                    {manage_link}
                    <button
                        type="button"
                        id="btn-submit-send-device"
                        class="btn btn-primary"
                        prop:disabled=sending
                        on:click=move |_| submit(false)
                    >
                        <Icon name=IconName::Upload />
                        {move || submit_label(lang.pick("Envoyer vers la liseuse", "Send to e-reader"))}
                    </button>
                </div>
            }
            .into_any()
        }
    }
    };

    let status_class = move || match status.get() {
        Some(SendStatus::Sending(_)) => "send-status status-info",
        _ => "send-status status-danger",
    };
    let status_text = move || match status.get() {
        Some(SendStatus::Sending(email)) => {
            format!(
                "{} {email}…",
                lang.pick("Envoi de l'ebook vers", "Sending ebook to")
            )
        }
        Some(SendStatus::Failed(message)) => {
            format!("{} {message}", lang.pick("Échec :", "Failed:"))
        }
        Some(SendStatus::SmtpMissing) | None => String::new(),
    };
    let smtp_missing = move || matches!(status.get(), Some(SendStatus::SmtpMissing));

    view! {
        <dialog
            id="device-picker-dialog"
            class="book-modal-dialog"
            aria-labelledby="device-picker-title"
            node_ref=dialog
            on:click=move |event: leptos::ev::MouseEvent| {
                if event.target() == event.current_target() {
                    close();
                }
            }
        >
            <div class="modal-card modal-card-picker">
                <div class="modal-header">
                    <div>
                        <h3 id="device-picker-title" class="modal-title">
                            <Icon name=IconName::Device />
                            {lang.pick("Envoyer vers une liseuse", "Send to E-reader")}
                        </h3>
                        <span id="device-picker-book-title" class="modal-subtitle">
                            {move || book_title.get()}
                        </span>
                    </div>
                    <button
                        type="button"
                        class="btn-modal-close"
                        on:click=move |_| close()
                        aria-label=lang.pick("Fermer la boîte de dialogue", "Close dialog")
                    >
                        <Icon name=IconName::Close />
                    </button>
                </div>
                <div class="modal-body modal-body-stack">
                    <div
                        id="device-picker-loading"
                        class="picker-loading"
                        hidden=move || !matches!(state.get(), PickerState::Loading)
                    >

                        <span>{lang.pick("Chargement des liseuses...", "Loading e-readers...")}</span>
                    </div>
                    <div
                        id="device-picker-content"
                        class="picker-content"
                        hidden=move || matches!(state.get(), PickerState::Loading)
                    >
                        {content}
                    </div>
                    <div
                        id="device-picker-status"
                        role="status"
                        class=status_class
                        hidden=move || status.with(Option::is_none)
                    >
                        {status_text}
                        <span id="device-picker-smtp-missing" hidden=move || !smtp_missing()>
                            {format!(
                                "{} ",
                                lang.pick(
                                    "Rien n'a été envoyé : aucun serveur d'e-mail (SMTP) n'est configuré.",
                                    "Nothing was sent: no email (SMTP) server is configured.",
                                )
                            )}
                            <a href="/settings/smtp">
                                {lang.pick("Configurer le SMTP", "Set up SMTP")}
                            </a>
                        </span>
                    </div>
                </div>
            </div>
        </dialog>
    }
}
