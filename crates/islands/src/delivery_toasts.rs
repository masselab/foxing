use crate::browser::{forget_value, store_value, stored_value};
use crate::bus::{self, FollowedDelivery};
use crate::http::{get_json_reporting_failure, post_json_explaining_failure};
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use crate::problem::refusal_for_status;
use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

const STORAGE_KEY: &str = "foxing-followed-deliveries";
const POLL_INTERVAL_MS: u32 = 1_500;
const SENT_TOAST_MS: u32 = 8_000;

#[derive(Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum DeliveryProgress {
    Sending,
    Sent,
    Failed { status: u16 },
}

#[derive(Deserialize)]
pub(crate) struct DeliveryStarted {
    pub delivery_id: String,
}

#[derive(Serialize)]
pub(crate) struct SendPayload<'a> {
    pub recipient_email: &'a str,
}

#[derive(Clone, PartialEq)]
enum Phase {
    Sending,
    Sent,
    Failed(String),
}

impl Phase {
    fn key(&self) -> u8 {
        match self {
            Self::Sending => 0,
            Self::Sent => 1,
            Self::Failed(_) => 2,
        }
    }
}

#[derive(Clone)]
struct Toast {
    delivery: FollowedDelivery,
    phase: Phase,
}

fn followed_deliveries() -> Vec<FollowedDelivery> {
    stored_value(STORAGE_KEY)
        .and_then(|stored| serde_json::from_str(&stored).ok())
        .unwrap_or_default()
}

fn remember(deliveries: &[FollowedDelivery]) {
    match serde_json::to_string(deliveries) {
        Ok(stored) if !deliveries.is_empty() => store_value(STORAGE_KEY, &stored),
        _ => forget_value(STORAGE_KEY),
    }
}

fn keep_following(delivery: &FollowedDelivery) {
    let mut followed = followed_deliveries();
    if !followed
        .iter()
        .any(|known| known.delivery_id == delivery.delivery_id)
    {
        followed.push(delivery.clone());
        remember(&followed);
    }
}

fn stop_following(delivery_id: &str) {
    let mut followed = followed_deliveries();
    followed.retain(|known| known.delivery_id != delivery_id);
    remember(&followed);
}

pub(crate) fn send_url(file_id: &str) -> String {
    format!("/api/books/{file_id}/send-to-device")
}

fn failure_reason(lang: Lang, status: u16) -> String {
    refusal_for_status(lang, status)
        .unwrap_or_else(|| lang.pick("l'envoi n'a pas abouti.", "the book was not sent."))
        .to_string()
}

async fn outcome(delivery_id: &str, lang: Lang) -> Phase {
    let url = format!("/api/deliveries/{delivery_id}");
    loop {
        TimeoutFuture::new(POLL_INTERVAL_MS).await;
        match get_json_reporting_failure::<DeliveryProgress>(&url, "").await {
            Ok(DeliveryProgress::Sending) => {}
            Ok(DeliveryProgress::Sent) => return Phase::Sent,
            Ok(DeliveryProgress::Failed { status }) => {
                return Phase::Failed(failure_reason(lang, status))
            }
            Err(failure) if failure.status == Some(404) => {
                return Phase::Failed(
                    lang.pick(
                        "le suivi de cet envoi n'est plus disponible.",
                        "this send can no longer be followed.",
                    )
                    .to_string(),
                )
            }
            Err(failure) if failure.status == Some(401) => {
                return Phase::Failed(failure_reason(lang, 401))
            }
            Err(_) => {}
        }
    }
}

fn set_phase(toasts: RwSignal<Vec<Toast>>, delivery_id: &str, phase: Phase) {
    toasts.update(|toasts| {
        if let Some(toast) = toasts
            .iter_mut()
            .find(|toast| toast.delivery.delivery_id == delivery_id)
        {
            toast.phase = phase;
        }
    });
}

fn dismiss(toasts: RwSignal<Vec<Toast>>, delivery_id: &str) {
    toasts.update(|toasts| toasts.retain(|toast| toast.delivery.delivery_id != delivery_id));
}

fn follow(toasts: RwSignal<Vec<Toast>>, delivery: FollowedDelivery, lang: Lang) {
    let known = toasts.with_untracked(|toasts| {
        toasts
            .iter()
            .any(|toast| toast.delivery.delivery_id == delivery.delivery_id)
    });
    if known {
        return;
    }
    toasts.update(|toasts| {
        toasts.push(Toast {
            delivery: delivery.clone(),
            phase: Phase::Sending,
        })
    });
    spawn_local(async move {
        let id = delivery.delivery_id.clone();
        let phase = outcome(&id, lang).await;
        stop_following(&id);
        let sent = phase == Phase::Sent;
        if sent {
            bus::mark_sent(&delivery.file_id);
        }
        set_phase(toasts, &id, phase);
        if sent {
            TimeoutFuture::new(SENT_TOAST_MS).await;
            dismiss(toasts, &id);
        }
    });
}

fn retry(toasts: RwSignal<Vec<Toast>>, failed: FollowedDelivery, lang: Lang) {
    set_phase(toasts, &failed.delivery_id, Phase::Sending);
    spawn_local(async move {
        let payload = SendPayload {
            recipient_email: &failed.recipient_email,
        };
        let fallback = lang.pick("Erreur lors de l'envoi", "Error while sending");
        match post_json_explaining_failure::<_, DeliveryStarted>(
            &send_url(&failed.file_id),
            &payload,
            fallback,
        )
        .await
        {
            Ok(started) => {
                dismiss(toasts, &failed.delivery_id);
                bus::follow_delivery(FollowedDelivery {
                    delivery_id: started.delivery_id,
                    ..failed
                });
            }
            Err(refused) => set_phase(
                toasts,
                &failed.delivery_id,
                Phase::Failed(
                    refused
                        .reason(lang)
                        .unwrap_or_else(|| failure_reason(lang, 0)),
                ),
            ),
        }
    });
}

#[component]
fn DeliveryToast(toast: Toast, toasts: RwSignal<Vec<Toast>>, lang: Lang) -> impl IntoView {
    let Toast { delivery, phase } = toast;
    let title = &delivery.book_title;
    let recipient = &delivery.recipient;
    let (class, icon, headline, detail) = match &phase {
        Phase::Sending => (
            "toast toast-sending",
            view! { <span class="spinner"></span> }.into_any(),
            lang.pick(
                format!("Envoi de « {title} »…"),
                format!("Sending “{title}”…"),
            ),
            lang.pick(
                format!("vers {recipient}. Vous pouvez continuer à naviguer."),
                format!("to {recipient}. You can keep browsing."),
            ),
        ),
        Phase::Sent => (
            "toast toast-sent",
            view! { <Icon name=IconName::Check /> }.into_any(),
            lang.pick(format!("« {title} » envoyé"), format!("“{title}” sent")),
            lang.pick(
                format!("à {recipient}, il arrivera d'ici quelques minutes."),
                format!("to {recipient}, it will arrive within a few minutes."),
            ),
        ),
        Phase::Failed(reason) => (
            "toast toast-failed",
            view! { <Icon name=IconName::Warning /> }.into_any(),
            lang.pick(
                format!("Échec de l'envoi de « {title} »"),
                format!("Could not send “{title}”"),
            ),
            format!(
                "{}{}{reason}",
                lang.pick("Vers ", "To "),
                lang.pick(format!("{recipient} : "), format!("{recipient}: "))
            ),
        ),
    };
    let retry_button = matches!(phase, Phase::Failed(_)).then(|| {
        let failed = delivery.clone();
        view! {
            <button
                type="button"
                class="toast-action"
                on:click=move |_| retry(toasts, failed.clone(), lang)
            >
                {lang.pick("Réessayer", "Retry")}
            </button>
        }
    });
    let delivery_id = delivery.delivery_id.clone();
    view! {
        <div class=class>
            <span class="toast-icon">{icon}</span>
            <div class="toast-body">
                <p class="toast-title">{headline}</p>
                <p class="toast-detail">{detail}</p>
                {retry_button}
            </div>
            <button
                type="button"
                class="toast-close"
                aria-label=lang.pick("Masquer la notification", "Dismiss notification")
                on:click=move |_| dismiss(toasts, &delivery_id)
            >
                <Icon name=IconName::Close />
            </button>
        </div>
    }
}

#[island]
pub fn DeliveryToasts(lang: Lang) -> impl IntoView {
    let toasts = RwSignal::new(Vec::<Toast>::new());
    let started = bus::started_deliveries();

    Effect::new(move |_| {
        for delivery in followed_deliveries() {
            follow(toasts, delivery, lang);
        }
    });
    Effect::new(move |_| {
        if let Some(delivery) = started.get() {
            keep_following(&delivery);
            follow(toasts, delivery, lang);
        }
    });

    view! {
        <div
            id="delivery-toasts"
            class="toast-region"
            role="status"
            aria-label=lang.pick("Envois vers les liseuses", "Sends to e-readers")
        >
            <For
                each=move || toasts.get()
                key=|toast| (toast.delivery.delivery_id.clone(), toast.phase.key())
                let:toast
            >
                <DeliveryToast toast=toast toasts=toasts lang=lang />
            </For>
        </div>
    }
}
