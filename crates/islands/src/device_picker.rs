use crate::browser::{alert, open_modal, store_value, stored_value};
use crate::bus;
use crate::http::{get_json, post_json_ignoring_response};
use crate::lang::Lang;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const STORAGE_KEY: &str = "foxing-device-email";
const CUSTOM_CHOICE: &str = "__custom__";
const CLOSE_DELAY: Duration = Duration::from_millis(1400);
const DIALOG_STYLE: &str = "max-width: 480px; margin: auto; border-radius: var(--md-sys-shape-corner-extra-large);";
const OPTION_STYLE: &str = "min-height: 44px;";
const FIELD_STYLE: &str = "min-height: 44px; font-size: 1rem;";

#[derive(Clone, Deserialize)]
struct DeviceEntry {
    name: String,
    email: String,
    kind: String,
}

#[derive(Serialize)]
struct SendPayload {
    recipient_email: String,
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
    Sent(String),
    Failed(String),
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
pub fn DevicePicker(lang: Lang) -> impl IntoView {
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
        let Some(request) = requests.get() else { return };
        file_id.set(request.file_id);
        book_title.set(if request.title.is_empty() { "Ebook".to_string() } else { request.title });
        state.set(PickerState::Loading);
        status.set(None);
        custom_email.set(String::new());
        if let Some(dialog) = dialog.get_untracked() {
            open_modal(&dialog);
        }
        spawn_local(async move {
            let failure = lang.pick("Impossible de charger les liseuses", "Could not load e-readers");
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
                alert(lang.pick("Veuillez sélectionner une liseuse", "Please select an e-reader"));
                return;
            }
            if choice == CUSTOM_CHOICE {
                custom_email.get_untracked().trim().to_string()
            } else {
                choice.trim().to_string()
            }
        };
        if email.is_empty() {
            alert(lang.pick("Veuillez renseigner une adresse email valide", "Please enter a valid email address"));
            return;
        }
        store_value(STORAGE_KEY, &email);
        status.set(Some(SendStatus::Sending(email.clone())));
        let target_file = file_id.get_untracked();
        spawn_local(async move {
            let url = format!("/api/books/{target_file}/send-to-device");
            let failure = lang.pick("Erreur lors de l'envoi", "Error while sending");
            let payload = SendPayload { recipient_email: email.clone() };
            match post_json_ignoring_response(&url, &payload, failure).await {
                Ok(()) => {
                    bus::mark_sent(&target_file);
                    status.set(Some(SendStatus::Sent(email)));
                    set_timeout(close, CLOSE_DELAY);
                }
                Err(message) => status.set(Some(SendStatus::Failed(message))),
            }
        });
    };

    let sending = move || matches!(status.get(), Some(SendStatus::Sending(_)));
    let submit_label = move |idle: &'static str| match status.get() {
        Some(SendStatus::Sending(_)) => format!("⏳ {}", lang.pick("Envoi en cours...", "Sending...")),
        Some(SendStatus::Failed(_)) => format!("📤 {}", lang.pick("Réessayer l'envoi", "Retry sending")),
        _ => format!("📤 {idle}"),
    };

    let content = move || match state.get() {
        PickerState::Loading => ().into_any(),
        PickerState::Failed(message) => view! {
            <div style="color: #fca5a5; font-size: 0.9rem;">
                {format!("{} {message}", lang.pick("Erreur :", "Error:"))}
            </div>
        }
        .into_any(),
        PickerState::Ready(devices) if devices.is_empty() => view! {
            <div class="empty-state-card" style="padding: 1.5rem; text-align: center;">
                <span style="font-size: 2.2rem; display: block; margin-bottom: 0.5rem;" aria-hidden="true">"📱"</span>
                <h4 style="margin-bottom: 0.35rem; color: var(--md-sys-color-on-surface);">
                    {lang.pick("Aucune liseuse configurée", "No e-reader configured")}
                </h4>
                <p style="font-size: 0.85rem; color: var(--md-sys-color-on-surface-variant); margin-bottom: 1.25rem;">
                    {lang.pick(
                        "Enregistrez vos liseuses dans les Paramètres pour envoyer vos ebooks d'un simple clic.",
                        "Save your e-readers in Settings to send ebooks with one click.",
                    )}
                </p>
                <a href="/settings/devices" class="btn btn-primary" style="margin-bottom: 1.25rem; min-height: 44px;">
                    {lang.pick("⚙️ Configurer mes liseuses", "⚙️ Configure e-readers")}
                </a>
                <div style="border-top: 1px solid var(--md-sys-color-outline-variant); padding-top: 1rem; text-align: left;">
                    <label for="one-off-device-email" style="display: block; font-size: 0.85rem; font-weight: 600; margin-bottom: 0.35rem;">
                        {lang.pick("Ou envoi ponctuel vers une adresse :", "Or one-time send to address:")}
                    </label>
                    <input
                        type="email"
                        id="one-off-device-email"
                        class="form-control"
                        placeholder="votre_nom@kindle.com"
                        style="min-height: 44px; font-size: 1rem; margin-bottom: 0.75rem;"
                        prop:value=move || one_off_email.get()
                        on:input=move |ev| one_off_email.set(event_target_value(&ev))
                    />
                    <button
                        type="button"
                        id="btn-submit-send-device"
                        class="btn btn-secondary"
                        style="width: 100%; min-height: 44px;"
                        prop:disabled=sending
                        on:click=move |_| submit(true)
                    >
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
                        <label class="device-select-option" style=OPTION_STYLE>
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
            view! {
                <div style="display: flex; flex-direction: column; gap: 0.6rem;">
                    {options}
                    <label class="device-select-option" style=OPTION_STYLE>
                        <input
                            type="radio"
                            name="target_device_email"
                            value=CUSTOM_CHOICE
                            prop:checked=move || selection.get() == CUSTOM_CHOICE
                            on:change=move |ev| selection.set(event_target_value(&ev))
                        />
                        <div class="device-select-info">
                            <span class="device-select-name">
                                {lang.pick("✏️ Autre adresse e-mail...", "✏️ Other email address...")}
                            </span>
                        </div>
                    </label>
                    <div
                        id="custom-email-wrapper"
                        style="flex-direction: column; gap: 0.35rem; margin-top: 0.25rem;"
                        style:display=move || if selection.get() == CUSTOM_CHOICE { "flex" } else { "none" }
                    >
                        <input
                            type="email"
                            id="custom-device-email-input"
                            class="form-control"
                            placeholder="nom@kindle.com"
                            style=FIELD_STYLE
                            prop:value=move || custom_email.get()
                            on:input=move |ev| custom_email.set(event_target_value(&ev))
                        />
                    </div>
                </div>
                <div style="display: flex; gap: 0.75rem; align-items: center; justify-content: space-between; margin-top: 0.5rem; flex-wrap: wrap;">
                    <a href="/settings/devices" class="btn btn-ghost" style="font-size: 0.8rem; min-height: 44px;">
                        {lang.pick("⚙️ Gérer les liseuses", "⚙️ Manage e-readers")}
                    </a>
                    <button
                        type="button"
                        id="btn-submit-send-device"
                        class="btn btn-primary"
                        style="min-height: 44px;"
                        prop:disabled=sending
                        on:click=move |_| submit(false)
                    >
                        {move || submit_label(lang.pick("Envoyer vers la liseuse", "Send to e-reader"))}
                    </button>
                </div>
            }
            .into_any()
        }
    };

    let status_style = move || {
        let tone = match status.get() {
            Some(SendStatus::Sending(_)) => "background: rgba(168, 199, 250, 0.15); color: var(--md-sys-color-primary);",
            Some(SendStatus::Sent(_)) => "background: rgba(16, 185, 129, 0.15); color: #86efac;",
            _ => "background: rgba(239, 68, 68, 0.15); color: #fca5a5;",
        };
        format!("padding: 0.75rem 1rem; border-radius: var(--radius-sm); font-size: 0.9rem; font-weight: 500; {tone}")
    };
    let status_text = move || match status.get() {
        Some(SendStatus::Sending(email)) => {
            format!("⏳ {} {email}...", lang.pick("Envoi de l'ebook vers", "Sending ebook to"))
        }
        Some(SendStatus::Sent(email)) => {
            format!("✅ {} {email} !", lang.pick("Envoyé avec succès vers", "Sent successfully to"))
        }
        Some(SendStatus::Failed(message)) => format!("❌ {} {message}", lang.pick("Échec :", "Failed:")),
        None => String::new(),
    };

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
            <div class="modal-card" style=DIALOG_STYLE>
                <div class="modal-header">
                    <div>
                        <h3 id="device-picker-title" class="modal-title">
                            {lang.pick("📱 Envoyer vers une liseuse", "📱 Send to E-reader")}
                        </h3>
                        <span id="device-picker-book-title" style="display: block; font-size: 0.85rem; color: var(--md-sys-color-on-surface-variant); margin-top: 0.2rem;">
                            {move || book_title.get()}
                        </span>
                    </div>
                    <button
                        type="button"
                        class="btn-modal-close"
                        on:click=move |_| close()
                        aria-label=lang.pick("Fermer la boîte de dialogue", "Close dialog")
                    >
                        <span aria-hidden="true">"✕"</span>
                    </button>
                </div>
                <div class="modal-body" style="flex-direction: column; padding: 1.5rem; gap: 1.25rem;">
                    <div
                        id="device-picker-loading"
                        style="text-align: center; padding: 1.5rem; color: var(--md-sys-color-outline);"
                        style:display=move || if matches!(state.get(), PickerState::Loading) { "block" } else { "none" }
                    >
                        <span style="font-size: 1.5rem; display: block; margin-bottom: 0.5rem;" aria-hidden="true">"⏳"</span>
                        <span>{lang.pick("Chargement des liseuses...", "Loading e-readers...")}</span>
                    </div>
                    <div
                        id="device-picker-content"
                        style="flex-direction: column; gap: 1rem;"
                        style:display=move || if matches!(state.get(), PickerState::Loading) { "none" } else { "flex" }
                    >
                        {content}
                    </div>
                    <div
                        id="device-picker-status"
                        role="status"
                        style=status_style
                        style:display=move || if status.with(Option::is_some) { "block" } else { "none" }
                    >
                        {status_text}
                    </div>
                </div>
            </div>
        </dialog>
    }
}
