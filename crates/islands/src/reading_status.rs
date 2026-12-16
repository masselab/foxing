use crate::browser::alert;
use crate::http::{delete_ignoring_response, get_json, put_json_ignoring_response};
use crate::lang::Lang;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

const STATUSES: [&str; 4] = ["want_to_read", "reading", "read", "abandoned"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatusLoad {
    NotLoaded,
    Loading,
    Shown,
    Unavailable,
}

#[derive(Deserialize)]
struct StatusView {
    status: Option<String>,
}

#[derive(Serialize)]
struct SetStatus<'a> {
    status: &'a str,
}

fn status_label(lang: Lang, code: &str) -> &'static str {
    match code {
        "want_to_read" => lang.pick("À lire", "Want to read"),
        "reading" => lang.pick("En cours", "Reading"),
        "read" => lang.pick("Lu", "Read"),
        _ => lang.pick("Abandonné", "Abandoned"),
    }
}

fn status_url(book_id: &str) -> String {
    format!("/api/books/{book_id}/reading-status")
}

pub fn load_reading_status(
    book_id: String,
    load: RwSignal<StatusLoad>,
    status: RwSignal<Option<String>>,
    lang: Lang,
) {
    if load.get_untracked() != StatusLoad::NotLoaded {
        return;
    }
    load.set(StatusLoad::Loading);
    spawn_local(async move {
        let fallback = lang.pick("Statut indisponible", "Status unavailable");
        match get_json::<StatusView>(&status_url(&book_id), fallback).await {
            Ok(view) => {
                status.set(view.status);
                load.set(StatusLoad::Shown);
            }
            Err(_) => load.set(StatusLoad::Unavailable),
        }
    });
}

#[component]
pub fn ReadingStatusChips(
    book_id: String,
    load: RwSignal<StatusLoad>,
    status: RwSignal<Option<String>>,
    lang: Lang,
) -> impl IntoView {
    let saving = RwSignal::new(false);
    let label = lang.pick("Ma lecture : ", "My reading: ");
    let chips = STATUSES
        .into_iter()
        .map(|code| {
            let book_id = book_id.clone();
            let choose = move |_| {
                if saving.get_untracked() {
                    return;
                }
                let next = if status.get_untracked().as_deref() == Some(code) {
                    None
                } else {
                    Some(code)
                };
                saving.set(true);
                let url = status_url(&book_id);
                spawn_local(async move {
                    let fallback = lang.pick(
                        "Impossible d'enregistrer le statut de lecture",
                        "Could not save the reading status",
                    );
                    let saved = match next {
                        Some(code) => {
                            put_json_ignoring_response(&url, &SetStatus { status: code }, fallback)
                                .await
                        }
                        None => delete_ignoring_response(&url, fallback).await,
                    };
                    match saved {
                        Ok(()) => status.set(next.map(str::to_string)),
                        Err(_) => alert(fallback),
                    }
                    saving.set(false);
                });
            };
            let active = move || status.with(|current| current.as_deref() == Some(code));
            view! {
                <li>
                    <button
                        type="button"
                        class=move || if active() { "chip chip-sm active" } else { "chip chip-sm" }
                        aria-pressed=move || active().to_string()
                        data-reading-status=code
                        disabled=move || saving.get()
                        on:click=choose
                    >
                        {status_label(lang, code)}
                    </button>
                </li>
            }
        })
        .collect_view();
    view! {
        <div
            class="modal-meta modal-tags reading-status"
            role="group"
            aria-label=label.trim_end_matches([' ', ':'])
            hidden=move || load.get() != StatusLoad::Shown
        >
            <span class="meta-label">{label}</span>
            <ul class="tag-list">{chips}</ul>
        </div>
    }
}
