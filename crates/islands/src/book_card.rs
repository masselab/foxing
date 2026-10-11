use crate::bus;
use crate::browser::{alert, open_modal};
use crate::http::{patch_json, post_empty};
use crate::lang::Lang;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

const PREVIEW_CHARS: usize = 100;
const SUCCESS_COLOR: &str = "#86efac";
const FIELD_STYLE: &str = "width: 100%; border-radius: var(--md-sys-shape-corner-medium); border: 1px solid var(--md-sys-color-outline-variant); background: var(--md-sys-color-surface-container); color: var(--md-sys-color-on-surface); padding: 0.6rem 0.85rem; font-size: 1rem;";
const LABEL_STYLE: &str = "font-size: 0.875rem; font-weight: 600; color: var(--md-sys-color-on-surface-variant);";
const GROUP_STYLE: &str = "display: flex; flex-direction: column; gap: 0.35rem;";

#[derive(Clone, Serialize, Deserialize)]
pub struct BookFileData {
    pub id: String,
    pub format: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BookCardData {
    pub id: String,
    pub title: String,
    pub author: String,
    pub description: Option<String>,
    pub has_cover: bool,
    pub added_on: String,
    pub files: Vec<BookFileData>,
}

#[derive(Serialize)]
struct MetadataUpdate {
    title: String,
    author_name: String,
    description: Option<String>,
}

#[derive(Deserialize)]
struct UpdatedBook {
    title: String,
    description: Option<String>,
}

#[derive(Deserialize)]
struct CompressionSummary {
    bytes_saved: u64,
}

#[derive(Clone, PartialEq)]
enum CompressState {
    Idle,
    Working,
    Done(String),
}

fn non_blank(text: Option<String>) -> Option<String> {
    text.filter(|value| !value.trim().is_empty())
}

fn preview_of(description: &str) -> String {
    if description.chars().count() > PREVIEW_CHARS {
        let head: String = description.chars().take(PREVIEW_CHARS).collect();
        format!("{head}…")
    } else {
        description.to_string()
    }
}

fn human_size(bytes: u64) -> String {
    if bytes > 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes > 1024 {
        format!("{} KB", (bytes as f64 / 1024.0).round() as u64)
    } else {
        format!("{bytes} B")
    }
}

#[component]
fn FileActionRow(file: BookFileData, title: RwSignal<String>, lang: Lang) -> impl IntoView {
    let compress = RwSignal::new(CompressState::Idle);
    let sent_files = bus::sent_files();
    let file_id = file.id.clone();
    let format = file.format.clone();

    let start_compress = {
        let file_id = file_id.clone();
        move |_| {
            if compress.get_untracked() != CompressState::Idle {
                return;
            }
            compress.set(CompressState::Working);
            let url = format!("/api/books/{file_id}/compress");
            spawn_local(async move {
                let failure = lang.pick("Erreur lors de la compression", "Compression failed");
                match post_empty::<CompressionSummary>(&url, failure).await {
                    Ok(summary) => compress.set(CompressState::Done(human_size(summary.bytes_saved))),
                    Err(message) => {
                        compress.set(CompressState::Idle);
                        alert(&message);
                    }
                }
            });
        }
    };

    let request_send = {
        let file_id = file_id.clone();
        move |_| bus::request_send(file_id.clone(), title.get_untracked())
    };

    let is_sent = {
        let file_id = file_id.clone();
        move || sent_files.with(|files| files.contains(&file_id))
    };
    let send_color = {
        let is_sent = is_sent.clone();
        move || is_sent().then_some(SUCCESS_COLOR)
    };
    let send_label = move || {
        if is_sent() {
            lang.pick("✅ Envoyé !", "✅ Sent!").to_string()
        } else {
            format!("📱 {}", lang.pick("Liseuse", "E-Reader"))
        }
    };

    let read_word = lang.pick("Lire", "Read");
    let download_word = lang.pick("Télécharger", "Download");
    let optimize_word = lang.pick("Optimiser", "Optimize");
    let send_word = lang.pick("Liseuse", "E-Reader");

    let read_aria = {
        let format = format.clone();
        move || format!("{read_word} {} ({format})", title.get())
    };
    let download_aria = {
        let format = format.clone();
        move || format!("{download_word} {} ({format})", title.get())
    };
    let send_aria = move || format!("{send_word} {}", title.get());
    let compress_label = move || match compress.get() {
        CompressState::Idle => format!("🗜️ {optimize_word}"),
        CompressState::Working => format!("⏳ {}", lang.pick("Compression...", "Compressing...")),
        CompressState::Done(saved) => format!("✅ -{saved}"),
    };
    let compress_color = move || matches!(compress.get(), CompressState::Done(_)).then_some(SUCCESS_COLOR);

    view! {
        <div class="modal-file-action-row" style="display: flex; gap: 0.5rem; flex-wrap: wrap; align-items: center;">
            <a href=format!("/reader/{file_id}") class="btn btn-primary btn-read-modal" aria-label=read_aria>
                <span aria-hidden="true">"📖 "</span>
                {format!("{read_word} ({format})")}
            </a>
            <a href=format!("/api/books/{file_id}/download") class="btn btn-ghost btn-download-modal" download aria-label=download_aria>
                <span aria-hidden="true">"📥 "</span>
                {format!("{download_word} ({format})")}
            </a>
            <button
                type="button"
                class="btn btn-ghost btn-sm btn-compress-modal"
                title=optimize_word
                prop:disabled=move || compress.get() != CompressState::Idle
                style:color=compress_color
                on:click=start_compress
            >
                {compress_label}
            </button>
            <button
                type="button"
                class="btn btn-ghost btn-sm btn-send-modal"
                aria-label=send_aria
                title=send_word
                style:color=send_color
                on:click=request_send
            >
                {send_label}
            </button>
        </div>
    }
}

#[island]
pub fn BookCardIsland(book: BookCardData, lang: Lang) -> impl IntoView {
    let title = RwSignal::new(book.title.clone());
    let author = RwSignal::new(book.author.clone());
    let description = RwSignal::new(non_blank(book.description.clone()));
    let editing = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let edit_title = RwSignal::new(book.title.clone());
    let edit_author = RwSignal::new(book.author.clone());
    let edit_description = RwSignal::new(non_blank(book.description.clone()).unwrap_or_default());
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let title_input = NodeRef::<leptos::html::Input>::new();

    let open_details = move |_: leptos::ev::MouseEvent| {
        if let Some(dialog) = dialog.get_untracked() {
            open_modal(&dialog);
        }
    };
    let close_details = move |_: leptos::ev::MouseEvent| {
        if let Some(dialog) = dialog.get_untracked() {
            dialog.close();
        }
    };
    let close_on_backdrop = move |event: leptos::ev::MouseEvent| {
        if event.target() == event.current_target() {
            if let Some(dialog) = dialog.get_untracked() {
                dialog.close();
            }
        }
    };

    let toggle_edit = move |_| {
        let entering = !editing.get_untracked();
        editing.set(entering);
        if entering {
            request_animation_frame(move || {
                if let Some(input) = title_input.get_untracked() {
                    let _ = input.focus();
                }
            });
        }
    };
    let cancel_edit = move |_| {
        edit_title.set(title.get_untracked());
        edit_author.set(author.get_untracked());
        edit_description.set(description.get_untracked().unwrap_or_default());
        editing.set(false);
    };

    let book_id = book.id.clone();
    let save = move |_| {
        if saving.get_untracked() {
            return;
        }
        let new_title = edit_title.get_untracked().trim().to_string();
        let new_author = edit_author.get_untracked().trim().to_string();
        let new_description = edit_description.get_untracked().trim().to_string();
        if new_title.is_empty() {
            alert(lang.pick("Le titre ne peut pas être vide.", "The title cannot be empty."));
            return;
        }
        if new_author.is_empty() {
            alert(lang.pick("L'auteur ne peut pas être vide.", "The author cannot be empty."));
            return;
        }
        saving.set(true);
        let url = format!("/api/books/{book_id}");
        let payload = MetadataUpdate {
            title: new_title,
            author_name: new_author.clone(),
            description: (!new_description.is_empty()).then_some(new_description),
        };
        spawn_local(async move {
            let failure = lang.pick("Erreur lors de la mise à jour des métadonnées", "Could not update the metadata");
            match patch_json::<_, UpdatedBook>(&url, &payload, failure).await {
                Ok(updated) => {
                    let updated_description = non_blank(updated.description);
                    title.set(updated.title.clone());
                    author.set(new_author.clone());
                    description.set(updated_description.clone());
                    edit_title.set(updated.title);
                    edit_author.set(new_author);
                    edit_description.set(updated_description.unwrap_or_default());
                    editing.set(false);
                }
                Err(message) => alert(&message),
            }
            saving.set(false);
        });
    };

    let read_word = lang.pick("Lire", "Read");
    let details_word = lang.pick("Détails", "Details");
    let details_aria = move || {
        format!("{} {}", lang.pick("Voir les détails de", "View details of"), title.get())
    };

    let cover = if book.has_cover {
        let cover_url = format!("/api/covers/{}", book.id);
        view! { <img src=cover_url alt=move || title.get() class="book-cover" loading="lazy" /> }.into_any()
    } else {
        view! {
            <div class="placeholder-cover">
                <span class="icon" aria-hidden="true">"📖"</span>
                <span class="format-badge">"EBOOK"</span>
            </div>
        }
        .into_any()
    };
    let modal_cover = if book.has_cover {
        let cover_url = format!("/api/covers/{}", book.id);
        let alt = move || format!("{} {}", lang.pick("Couverture de", "Cover of"), title.get());
        view! { <img src=cover_url alt=alt class="modal-cover" loading="lazy" /> }.into_any()
    } else {
        view! {
            <div class="modal-placeholder-cover">
                <span class="icon" aria-hidden="true">"📖"</span>
                <span class="format-badge">"EBOOK"</span>
            </div>
        }
        .into_any()
    };

    let format_tags = book
        .files
        .iter()
        .map(|file| view! { <span class="card-format-tag">{file.format.clone()}</span> })
        .collect_view();

    let primary_actions = match book.files.first() {
        Some(file) => {
            let read_url = format!("/reader/{}", file.id);
            let download_url = format!("/api/books/{}/download", file.id);
            let format = file.format.clone();
            let read_aria = move || format!("{read_word} {}", title.get());
            let download_aria = {
                let format = format.clone();
                move || {
                    format!(
                        "{} {} {} {format}",
                        lang.pick("Télécharger", "Download"),
                        title.get(),
                        lang.pick("au format", "in")
                    )
                }
            };
            let download_title = format!("{} ({format})", lang.pick("Télécharger", "Download"));
            view! {
                <div class="card-actions">
                    <a href=read_url class="btn btn-secondary btn-sm btn-read" aria-label=read_aria>
                        <span aria-hidden="true">"📖 "</span>
                        {read_word}
                    </a>
                    <a href=download_url class="btn btn-secondary btn-sm btn-download" download aria-label=download_aria title=download_title>
                        <span aria-hidden="true">"📥 "</span>
                        {format}
                    </a>
                </div>
            }
            .into_any()
        }
        None => view! {
            <div class="card-actions card-actions-single">
                <button type="button" class="btn btn-ghost btn-sm btn-details" on:click=open_details aria-label=details_aria>
                    <span aria-hidden="true">"ℹ️ "</span>
                    {details_word}
                </button>
            </div>
        }
        .into_any(),
    };

    let description_preview = move || {
        description.get().map(|full| {
            view! { <p class="book-desc-preview" title=full.clone()>{preview_of(&full)}</p> }
        })
    };

    let synopsis = move || match description.get() {
        Some(text) => view! {
            <div class="modal-synopsis">
                <h4>{lang.pick("Résumé", "Summary")}</h4>
                <p class="synopsis-text">{text}</p>
            </div>
        }
        .into_any(),
        None => view! {
            <div class="modal-synopsis modal-synopsis-empty">
                <p>{lang.pick("Aucun résumé disponible.", "No summary available.")}</p>
            </div>
        }
        .into_any(),
    };

    let file_rows = book
        .files
        .iter()
        .cloned()
        .map(|file| view! { <FileActionRow file=file title=title lang=lang /> })
        .collect_view();

    let modal_id = format!("modal-{}", book.id);
    let modal_title_id = format!("modal-title-{}", book.id);
    let view_id = format!("modal-view-{}", book.id);
    let edit_id = format!("modal-edit-{}", book.id);
    let title_field_id = format!("edit-title-{}", book.id);
    let author_field_id = format!("edit-author-{}", book.id);
    let description_field_id = format!("edit-desc-{}", book.id);

    view! {
        <article class="book-card" data-book-id=book.id.clone()>
            <div class="cover-wrapper" on:click=open_details style="cursor: pointer;">
                {cover}
            </div>
            <div class="book-details">
                <div class="card-meta-row">
                    <div class="card-format-tags">{format_tags}</div>
                    <button
                        type="button"
                        class="btn-card-info"
                        on:click=open_details
                        aria-label=details_aria
                        title=details_word
                    >
                        <span aria-hidden="true">"ℹ️"</span>
                    </button>
                </div>
                <h3 class="book-title" title=move || title.get() on:click=open_details style="cursor: pointer;">
                    {move || title.get()}
                </h3>
                <p class="book-author">{move || author.get()}</p>
                {description_preview}
                {primary_actions}
            </div>
            <dialog id=modal_id class="book-modal-dialog" aria-labelledby=modal_title_id.clone() node_ref=dialog on:click=close_on_backdrop>
                <div class="modal-card">
                    <div class="modal-header">
                        <h3 id=modal_title_id.clone() class="modal-title">{move || title.get()}</h3>
                        <div class="modal-header-actions" style="display: flex; align-items: center; gap: 0.5rem;">
                            <button
                                type="button"
                                class="btn btn-ghost btn-sm btn-edit-toggle"
                                on:click=toggle_edit
                                aria-label=lang.pick("Éditer", "Edit")
                                title=lang.pick("Éditer", "Edit")
                            >
                                <span aria-hidden="true">"✏️ "</span>
                                {lang.pick("Éditer", "Edit")}
                            </button>
                            <button
                                type="button"
                                class="btn-modal-close"
                                on:click=close_details
                                aria-label=lang.pick("Fermer", "Close")
                                title=lang.pick("Fermer", "Close")
                            >
                                <span aria-hidden="true">"✕"</span>
                                <kbd class="kbd-hint">{lang.pick("Échap", "Esc")}</kbd>
                            </button>
                        </div>
                    </div>
                    <div class="modal-body">
                        <div class="modal-media">{modal_cover}</div>
                        <div class="modal-info">
                            <div id=view_id class="modal-view-pane" style:display=move || if editing.get() { "none" } else { "block" }>
                                <p class="modal-meta">
                                    <span class="meta-label">{lang.pick("Auteur : ", "Author: ")}</span>
                                    <span class="meta-value">{move || author.get()}</span>
                                </p>
                                <p class="modal-meta">
                                    <span class="meta-label">{lang.pick("Ajouté le : ", "Added: ")}</span>
                                    <span class="meta-value">{book.added_on.clone()}</span>
                                </p>
                                {synopsis}
                                <div class="modal-actions">{file_rows}</div>
                            </div>
                            <div
                                id=edit_id
                                class="modal-edit-pane"
                                style="flex-direction: column; gap: 0.85rem;"
                                style:display=move || if editing.get() { "flex" } else { "none" }
                            >
                                <div class="form-group" style=GROUP_STYLE>
                                    <label for=title_field_id.clone() class="form-label" style=LABEL_STYLE>
                                        {lang.pick("Titre :", "Title:")}
                                    </label>
                                    <input
                                        type="text"
                                        id=title_field_id
                                        class="search-input"
                                        style=FIELD_STYLE
                                        required
                                        node_ref=title_input
                                        prop:value=move || edit_title.get()
                                        on:input=move |ev| edit_title.set(event_target_value(&ev))
                                    />
                                </div>
                                <div class="form-group" style=GROUP_STYLE>
                                    <label for=author_field_id.clone() class="form-label" style=LABEL_STYLE>
                                        {lang.pick("Auteur :", "Author:")}
                                    </label>
                                    <input
                                        type="text"
                                        id=author_field_id
                                        class="search-input"
                                        style=FIELD_STYLE
                                        required
                                        prop:value=move || edit_author.get()
                                        on:input=move |ev| edit_author.set(event_target_value(&ev))
                                    />
                                </div>
                                <div class="form-group" style=GROUP_STYLE>
                                    <label for=description_field_id.clone() class="form-label" style=LABEL_STYLE>
                                        {lang.pick("Résumé :", "Summary:")}
                                    </label>
                                    <textarea
                                        id=description_field_id
                                        class="search-input"
                                        rows="4"
                                        style=format!("{FIELD_STYLE} resize: vertical;")
                                        prop:value=move || edit_description.get()
                                        on:input=move |ev| edit_description.set(event_target_value(&ev))
                                    ></textarea>
                                </div>
                                <div class="edit-actions" style="display: flex; gap: 0.75rem; align-items: center; margin-top: 0.5rem;">
                                    <button
                                        type="button"
                                        class="btn btn-primary btn-save-metadata"
                                        style="min-height: 44px;"
                                        prop:disabled=move || saving.get()
                                        on:click=save
                                    >
                                        <span aria-hidden="true">"💾 "</span>
                                        {lang.pick("Enregistrer", "Save")}
                                    </button>
                                    <button type="button" class="btn btn-ghost" style="min-height: 44px;" on:click=cancel_edit>
                                        {lang.pick("Annuler", "Cancel")}
                                    </button>
                                </div>
                            </div>
                        </div>
                    </div>
                </div>
            </dialog>
        </article>
    }
}
