use crate::browser::{alert, open_modal};
use crate::bus;
use crate::http::{patch_json, post_empty};
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};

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
    #[serde(default)]
    pub author_names: Vec<String>,
    #[serde(default)]
    pub credits: Vec<CreditData>,
    #[serde(default)]
    pub series: Option<SeriesData>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub publication: PublicationData,
    pub description: Option<String>,
    pub has_cover: bool,
    pub added_on: String,
    pub files: Vec<BookFileData>,
    #[serde(default)]
    pub can_delete: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CreditData {
    pub role: String,
    pub name: String,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LanguageData {
    pub code: String,
    pub name: String,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PublicationData {
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub languages: Vec<LanguageData>,
    pub isbn: Option<String>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct SeriesData {
    pub name: String,
    pub index: f64,
}

pub fn series_filter_url(name: &str) -> String {
    format!(
        "/?{}",
        form_urlencoded::Serializer::new(String::new())
            .append_pair("sort", "series")
            .append_pair("series", name)
            .finish()
    )
}

pub fn filter_url(key: &str, value: &str) -> String {
    format!(
        "/?{}",
        form_urlencoded::Serializer::new(String::new())
            .append_pair(key, value)
            .finish()
    )
}

fn series_number(lang: Lang, index: f64) -> String {
    let number = if index.fract() == 0.0 {
        format!("{index:.0}")
    } else {
        index.to_string()
    };
    match lang {
        Lang::Fr => number.replace('.', ","),
        Lang::En => number,
    }
}

fn series_line(lang: Lang, series: &SeriesData) -> String {
    format!(
        "{}{}{}",
        series.name,
        lang.pick(", n° ", " #"),
        series_number(lang, series.index)
    )
}

fn credit_label(lang: Lang, role: &str) -> &'static str {
    match role {
        "edt" => lang.pick("Direction : ", "Editor: "),
        "trl" => lang.pick("Traduction : ", "Translator: "),
        "ill" => lang.pick("Illustrations : ", "Illustrator: "),
        _ => lang.pick("Contribution : ", "Contributor: "),
    }
}

#[derive(Serialize)]
struct MetadataUpdate {
    title: String,
    authors: String,
    description: Option<String>,
    series: Option<String>,
    series_index: Option<String>,
    tags: String,
    publisher: Option<String>,
    published: Option<String>,
    languages: String,
    isbn: Option<String>,
}

#[derive(Deserialize)]
struct NamedEntry {
    name: String,
}

#[derive(Deserialize)]
struct UpdatedSeries {
    series: NamedEntry,
    index: f64,
}

#[derive(Deserialize)]
struct UpdatedContributor {
    author: NamedEntry,
    role: String,
}

fn credited_names(contributors: Vec<UpdatedContributor>) -> Vec<String> {
    let has_author = contributors
        .iter()
        .any(|contributor| contributor.role == "Author");
    contributors
        .into_iter()
        .filter(|contributor| !has_author || contributor.role == "Author")
        .map(|contributor| contributor.author.name)
        .collect()
}

#[derive(Deserialize)]
struct UpdatedBook {
    title: String,
    contributors: Vec<UpdatedContributor>,
    description: Option<String>,
    series: Option<UpdatedSeries>,
    tags: Vec<NamedEntry>,
    publication: UpdatedPublication,
}

#[derive(Deserialize)]
struct UpdatedIdentifier {
    scheme: String,
    value: String,
}

#[derive(Deserialize)]
struct UpdatedPublication {
    publisher: Option<String>,
    published: Option<String>,
    languages: Vec<String>,
    identifiers: Vec<UpdatedIdentifier>,
}

impl UpdatedPublication {
    fn shown(self, previous: &[LanguageData]) -> PublicationData {
        PublicationData {
            publisher: self.publisher,
            published: self.published,
            languages: self
                .languages
                .into_iter()
                .map(|code| LanguageData {
                    name: previous
                        .iter()
                        .find(|known| known.code == code)
                        .map_or_else(|| code.clone(), |known| known.name.clone()),
                    code,
                })
                .collect(),
            isbn: self
                .identifiers
                .into_iter()
                .find(|identifier| identifier.scheme == "isbn")
                .map(|identifier| identifier.value),
        }
    }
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
                    Ok(summary) => {
                        compress.set(CompressState::Done(human_size(summary.bytes_saved)))
                    }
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
    let send_succeeded = {
        let is_sent = is_sent.clone();
        move || is_sent()
    };
    let send_label = move || {
        if is_sent() {
            lang.pick("Envoyé", "Sent").to_string()
        } else {
            lang.pick("Envoyer à la liseuse", "Send to e-reader")
                .to_string()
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
        CompressState::Idle => optimize_word.to_string(),
        CompressState::Working => lang.pick("Compression…", "Compressing…").to_string(),
        CompressState::Done(saved) => format!("−{saved}"),
    };
    let compress_succeeded = move || matches!(compress.get(), CompressState::Done(_));

    view! {
        <div class="modal-file-action-row">
            <a href=format!("/reader/{file_id}") class="btn btn-primary btn-read-modal" aria-label=read_aria>
                <Icon name=IconName::Read />
                {format!("{read_word} ({format})")}
            </a>
            <a href=format!("/api/books/{file_id}/download") class="btn btn-ghost btn-download-modal" download aria-label=download_aria>
                <Icon name=IconName::Download />
                {format!("{download_word} ({format})")}
            </a>
            <button
                type="button"
                class="btn btn-ghost btn-compress-modal"
                title=optimize_word
                prop:disabled=move || compress.get() != CompressState::Idle
                class:is-success=compress_succeeded
                on:click=start_compress
            >
                {compress_label}
            </button>
            <button
                type="button"
                class="btn btn-ghost btn-send-modal"
                aria-label=send_aria
                title=send_word
                class:is-success=send_succeeded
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
    let author_names = RwSignal::new(book.author_names.clone());
    let description = RwSignal::new(non_blank(book.description.clone()));
    let editing = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let edit_title = RwSignal::new(book.title.clone());
    let edit_author = RwSignal::new(book.author.clone());
    let edit_description = RwSignal::new(non_blank(book.description.clone()).unwrap_or_default());
    let series = RwSignal::new(book.series.clone());
    let tags = RwSignal::new(book.tags.clone());
    let edit_series = RwSignal::new(String::new());
    let edit_series_index = RwSignal::new(String::new());
    let edit_tags = RwSignal::new(String::new());
    let publication = RwSignal::new(book.publication.clone());
    let edit_publisher = RwSignal::new(String::new());
    let edit_published = RwSignal::new(String::new());
    let edit_languages = RwSignal::new(String::new());
    let edit_isbn = RwSignal::new(String::new());
    let reset_classification_fields = move || {
        let current = series.get_untracked();
        edit_series.set(current.as_ref().map(|s| s.name.clone()).unwrap_or_default());
        edit_series_index.set(
            current
                .as_ref()
                .map(|s| series_number(lang, s.index))
                .unwrap_or_default(),
        );
        edit_tags.set(tags.get_untracked().join(", "));
        let current = publication.get_untracked();
        edit_publisher.set(current.publisher.unwrap_or_default());
        edit_published.set(current.published.unwrap_or_default());
        edit_languages.set(
            current
                .languages
                .iter()
                .map(|language| language.code.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        );
        edit_isbn.set(current.isbn.unwrap_or_default());
    };
    reset_classification_fields();
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let title_input = NodeRef::<leptos::html::Input>::new();
    let delete_disclosure = NodeRef::<leptos::html::Details>::new();

    let close_delete_confirm = move || {
        if let Some(details) = delete_disclosure.get_untracked() {
            details.set_open(false);
        }
    };
    let open_details = move |_: leptos::ev::MouseEvent| {
        close_delete_confirm();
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
    let on_dialog_close = move |_: leptos::ev::Event| {
        close_delete_confirm();
    };
    let cancel_delete = move |_: leptos::ev::MouseEvent| {
        close_delete_confirm();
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
        reset_classification_fields();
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
        let new_series = edit_series.get_untracked().trim().to_string();
        let new_series_index = edit_series_index.get_untracked().trim().to_string();
        if new_title.is_empty() {
            alert(lang.pick(
                "Le titre ne peut pas être vide.",
                "The title cannot be empty.",
            ));
            return;
        }
        if new_author.is_empty() {
            alert(lang.pick(
                "L'auteur ne peut pas être vide.",
                "The author cannot be empty.",
            ));
            return;
        }
        saving.set(true);
        let url = format!("/api/books/{book_id}");
        let payload = MetadataUpdate {
            title: new_title,
            authors: new_author.clone(),
            description: (!new_description.is_empty()).then_some(new_description),
            series: (!new_series.is_empty()).then_some(new_series),
            series_index: (!new_series_index.is_empty()).then_some(new_series_index),
            tags: edit_tags.get_untracked(),
            publisher: non_blank(Some(edit_publisher.get_untracked())),
            published: non_blank(Some(edit_published.get_untracked())),
            languages: edit_languages.get_untracked(),
            isbn: non_blank(Some(edit_isbn.get_untracked())),
        };
        spawn_local(async move {
            let failure = lang.pick(
                "Erreur lors de la mise à jour des métadonnées",
                "Could not update the metadata",
            );
            match patch_json::<_, UpdatedBook>(&url, &payload, failure).await {
                Ok(updated) => {
                    let updated_description = non_blank(updated.description);
                    title.set(updated.title.clone());
                    author.set(new_author.clone());
                    author_names.set(credited_names(updated.contributors));
                    description.set(updated_description.clone());
                    edit_title.set(updated.title);
                    edit_author.set(new_author);
                    edit_description.set(updated_description.unwrap_or_default());
                    series.set(updated.series.map(|entry| SeriesData {
                        name: entry.series.name,
                        index: entry.index,
                    }));
                    tags.set(updated.tags.into_iter().map(|tag| tag.name).collect());
                    let known_languages = publication.get_untracked().languages;
                    publication.set(updated.publication.shown(&known_languages));
                    reset_classification_fields();
                    editing.set(false);
                }
                Err(refused) => alert(&refused.explained(lang, failure)),
            }
            saving.set(false);
        });
    };

    let details_aria = move || {
        format!(
            "{} {}",
            lang.pick("Voir les détails de", "View details of"),
            title.get()
        )
    };

    let has_cover = book.has_cover;
    let cover_broken = RwSignal::new(false);
    let cover_image = NodeRef::<leptos::html::Img>::new();
    Effect::new(move |_| {
        if let Some(image) = cover_image.get() {
            if image.complete() && image.natural_width() == 0 {
                cover_broken.set(true);
            }
        }
    });
    let show_cover = move || has_cover && !cover_broken.get();
    let cover_url = format!("/api/covers/{}", book.id);

    let card_cover_url = cover_url.clone();
    let cover = view! {
        <Show
            when=show_cover
            fallback=move || view! {
                <span class="placeholder-cover">
                    <span class="placeholder-title">{move || title.get()}</span>
                    <span class="placeholder-author">{move || author.get()}</span>
                </span>
            }
        >
            <img
                src=card_cover_url.clone()
                alt=move || title.get()
                class="book-cover"
                loading="lazy"
                node_ref=cover_image
                on:error=move |_| cover_broken.set(true)
            />
        </Show>
    };
    let modal_cover_alt =
        move || format!("{} {}", lang.pick("Couverture de", "Cover of"), title.get());
    let modal_cover = view! {
        <Show
            when=show_cover
            fallback=move || view! {
                <div class="modal-placeholder-cover">
                    <span class="placeholder-title">{move || title.get()}</span>
                    <span class="placeholder-author">{move || author.get()}</span>
                </div>
            }
        >
            <img
                src=cover_url.clone()
                alt=modal_cover_alt
                class="modal-cover"
                loading="lazy"
                on:error=move |_| cover_broken.set(true)
            />
        </Show>
    };

    let formats_line = book
        .files
        .iter()
        .map(|file| file.format.clone())
        .collect::<Vec<_>>()
        .join(", ");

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
    let author_hint_id = format!("edit-author-hint-{}", book.id);
    let author_links = move || {
        author_names
            .get()
            .into_iter()
            .enumerate()
            .map(|(position, name)| {
                let href = filter_url("author", &name);
                view! {
                    {(position > 0).then_some(" & ")}
                    <a class="meta-link" href=href>{name}</a>
                }
            })
            .collect_view()
    };
    let credit_rows = book
        .credits
        .iter()
        .map(|credit| {
            view! {
                <p class="modal-meta">
                    <span class="meta-label">{credit_label(lang, &credit.role)}</span>
                    <span class="meta-value">{credit.name.clone()}</span>
                </p>
            }
        })
        .collect::<Vec<_>>();
    let description_field_id = format!("edit-desc-{}", book.id);
    let series_field_id = format!("edit-series-{}", book.id);
    let series_index_field_id = format!("edit-series-index-{}", book.id);
    let tags_field_id = format!("edit-tags-{}", book.id);
    let tags_hint_id = format!("edit-tags-hint-{}", book.id);
    let publisher_field_id = format!("edit-publisher-{}", book.id);
    let published_field_id = format!("edit-published-{}", book.id);
    let languages_field_id = format!("edit-languages-{}", book.id);
    let languages_hint_id = format!("edit-languages-hint-{}", book.id);
    let isbn_field_id = format!("edit-isbn-{}", book.id);
    let publication_rows = move || {
        let current = publication.get();
        let publisher = current.publisher.map(|name| {
            let href = filter_url("publisher", &name);
            view! {
                <p class="modal-meta">
                    <span class="meta-label">{lang.pick("Éditeur : ", "Publisher: ")}</span>
                    <a class="meta-value meta-link" href=href>{name}</a>
                </p>
            }
        });
        let published = current.published.map(|date| {
            view! {
                <p class="modal-meta">
                    <span class="meta-label">{lang.pick("Publication : ", "Published: ")}</span>
                    <span class="meta-value">{date}</span>
                </p>
            }
        });
        let languages = (!current.languages.is_empty()).then(|| {
            let links = current
                .languages
                .into_iter()
                .map(|language| {
                    let href = filter_url("language", &language.code);
                    view! {
                        <li>
                            <a class="chip chip-sm" href=href lang=language.code>{language.name}</a>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <div class="modal-meta modal-tags">
                    <span class="meta-label">{lang.pick("Langues : ", "Languages: ")}</span>
                    <ul class="tag-list">{links}</ul>
                </div>
            }
        });
        let isbn = current.isbn.map(|isbn| {
            view! {
                <p class="modal-meta">
                    <span class="meta-label">{lang.pick("ISBN : ", "ISBN: ")}</span>
                    <span class="meta-value">{isbn}</span>
                </p>
            }
        });
        view! { {publisher} {published} {languages} {isbn} }
    };
    let series_row = move || {
        series.get().map(|current| {
            view! {
                <p class="modal-meta">
                    <span class="meta-label">{lang.pick("Série : ", "Series: ")}</span>
                    <a class="meta-value meta-link" href=series_filter_url(&current.name)>
                        {series_line(lang, &current)}
                    </a>
                </p>
            }
        })
    };
    let tag_row = move || {
        let current = tags.get();
        (!current.is_empty()).then(|| {
            let chips = current
                .into_iter()
                .map(|tag| {
                    let href = filter_url("tag", &tag);
                    view! {
                        <li>
                            <a class="chip chip-sm" href=href>{tag}</a>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <div class="modal-meta modal-tags">
                    <span class="meta-label">{lang.pick("Tags : ", "Tags: ")}</span>
                    <ul class="tag-list">{chips}</ul>
                </div>
            }
        })
    };
    let card_series = move || {
        series
            .get()
            .map(|current| view! { <p class="book-series">{series_line(lang, &current)}</p> })
    };

    let delete_section = book.can_delete.then(|| {
        let delete_action = format!("/api/books/{}/delete", book.id);
        let confirm_aria = lang.pick("Confirmer la suppression du livre", "Confirm book deletion");
        view! {
            <div class="modal-danger-zone">
                <details class="modal-delete-disclosure" node_ref=delete_disclosure>
                    <summary class="btn btn-ghost btn-sm btn-delete-book">
                        <Icon name=IconName::Trash />
                        {lang.pick("Supprimer ce livre", "Delete this book")}
                    </summary>
                    <div class="modal-delete-confirm" role="group" aria-label=confirm_aria>
                        <p class="modal-delete-message">
                            {move || format!(
                                "{}{}{}",
                                lang.pick("Supprimer définitivement « ", "Permanently delete \""),
                                title.get(),
                                lang.pick(" » et ses fichiers ?", "\" and its files?")
                            )}
                        </p>
                        <form action=delete_action method="post" class="modal-delete-actions">
                            <button type="submit" class="btn btn-danger btn-sm btn-confirm-delete">
                                <Icon name=IconName::Trash />
                                {lang.pick("Confirmer la suppression", "Confirm deletion")}
                            </button>
                            <button type="button" class="btn btn-ghost btn-sm btn-cancel-delete" on:click=cancel_delete>
                                {lang.pick("Annuler", "Cancel")}
                            </button>
                        </form>
                    </div>
                </details>
            </div>
        }
    });

    view! {
        <article class="book-card" data-book-id=book.id.clone()>
            <button type="button" class="cover-wrapper" on:click=open_details aria-label=details_aria>
                {cover}
            </button>
            <div class="book-details">
                <h3 class="book-title" title=move || title.get()>
                    <button type="button" class="book-title-button" on:click=open_details>
                        <span class="book-title-text">{move || title.get()}</span>
                    </button>
                </h3>
                <p class="book-author">{move || author.get()}</p>
                {card_series}
                <p class="book-formats">{formats_line}</p>
            </div>
            <dialog id=modal_id class="book-modal-dialog" aria-labelledby=modal_title_id.clone() node_ref=dialog on:click=close_on_backdrop on:close=on_dialog_close>
                <div class="modal-card">
                    <div class="modal-header">
                        <h3 id=modal_title_id.clone() class="modal-title">{move || title.get()}</h3>
                        <div class="modal-header-actions">
                            <button
                                type="button"
                                class="btn btn-ghost btn-sm btn-edit-toggle"
                                on:click=toggle_edit
                                aria-label=lang.pick("Éditer", "Edit")
                                title=lang.pick("Éditer", "Edit")
                            >
                                <Icon name=IconName::Edit />
                                <span class="btn-label">{lang.pick("Modifier", "Edit")}</span>
                            </button>
                            <button
                                type="button"
                                class="btn-modal-close"
                                on:click=close_details
                                aria-label=lang.pick("Fermer", "Close")
                                title=lang.pick("Fermer (Échap)", "Close (Esc)")
                            >
                                <Icon name=IconName::Close />
                            </button>
                        </div>
                    </div>
                    <div class="modal-body">
                        <div class="modal-media">{modal_cover}</div>
                        <div class="modal-info">
                            <div id=view_id class="modal-view-pane" hidden=move || editing.get()>
                                <p class="modal-meta">
                                    <span class="meta-label">
                                        {move || if author_names.with(Vec::len) > 1 {
                                            lang.pick("Auteurs : ", "Authors: ")
                                        } else {
                                            lang.pick("Auteur : ", "Author: ")
                                        }}
                                    </span>
                                    <span class="meta-value">{author_links}</span>
                                </p>
                                {credit_rows}
                                {series_row}
                                {tag_row}
                                {publication_rows}
                                <p class="modal-meta">
                                    <span class="meta-label">{lang.pick("Ajouté le : ", "Added: ")}</span>
                                    <span class="meta-value">{book.added_on.clone()}</span>
                                </p>
                                {synopsis}
                                <div class="modal-actions">{file_rows}</div>
                                {delete_section}
                            </div>
                            <div
                                id=edit_id
                                class="modal-edit-pane"
                                hidden=move || !editing.get()
                            >
                                <div class="form-group">
                                    <label for=title_field_id.clone() class="form-label">
                                        {lang.pick("Titre :", "Title:")}
                                    </label>
                                    <input
                                        type="text"
                                        id=title_field_id
                                        class="search-input"
                                        required
                                        node_ref=title_input
                                        prop:value=move || edit_title.get()
                                        on:input=move |ev| edit_title.set(event_target_value(&ev))
                                    />
                                </div>
                                <div class="form-group">
                                    <label for=author_field_id.clone() class="form-label">
                                        {lang.pick("Auteurs :", "Authors:")}
                                    </label>
                                    <input
                                        type="text"
                                        id=author_field_id
                                        class="search-input"
                                        required
                                        aria-describedby=author_hint_id.clone()
                                        prop:value=move || edit_author.get()
                                        on:input=move |ev| edit_author.set(event_target_value(&ev))
                                    />
                                    <p id=author_hint_id class="form-hint">
                                        {lang.pick(
                                            "Séparez plusieurs auteurs par « & ».",
                                            "Separate several authors with \"&\".",
                                        )}
                                    </p>
                                </div>
                                <div class="form-row">
                                    <div class="form-group form-group-grow">
                                        <label for=series_field_id.clone() class="form-label">
                                            {lang.pick("Série :", "Series:")}
                                        </label>
                                        <input
                                            type="text"
                                            id=series_field_id
                                            class="search-input"
                                            prop:value=move || edit_series.get()
                                            on:input=move |ev| edit_series.set(event_target_value(&ev))
                                        />
                                    </div>
                                    <div class="form-group form-group-narrow">
                                        <label for=series_index_field_id.clone() class="form-label">
                                            {lang.pick("Numéro :", "Number:")}
                                        </label>
                                        <input
                                            type="text"
                                            inputmode="decimal"
                                            id=series_index_field_id
                                            class="search-input"
                                            prop:value=move || edit_series_index.get()
                                            on:input=move |ev| edit_series_index.set(event_target_value(&ev))
                                        />
                                    </div>
                                </div>
                                <div class="form-group">
                                    <label for=tags_field_id.clone() class="form-label">
                                        {lang.pick("Tags :", "Tags:")}
                                    </label>
                                    <input
                                        type="text"
                                        id=tags_field_id
                                        class="search-input"
                                        aria-describedby=tags_hint_id.clone()
                                        prop:value=move || edit_tags.get()
                                        on:input=move |ev| edit_tags.set(event_target_value(&ev))
                                    />
                                    <p id=tags_hint_id class="form-hint">
                                        {lang.pick(
                                            "Séparez les tags par des virgules.",
                                            "Separate tags with commas.",
                                        )}
                                    </p>
                                </div>
                                <div class="form-row">
                                    <div class="form-group form-group-grow">
                                        <label for=publisher_field_id.clone() class="form-label">
                                            {lang.pick("Éditeur :", "Publisher:")}
                                        </label>
                                        <input
                                            type="text"
                                            id=publisher_field_id
                                            class="search-input"
                                            prop:value=move || edit_publisher.get()
                                            on:input=move |ev| edit_publisher.set(event_target_value(&ev))
                                        />
                                    </div>
                                    <div class="form-group form-group-date">
                                        <label for=published_field_id.clone() class="form-label">
                                            {lang.pick("Date :", "Date:")}
                                        </label>
                                        <input
                                            type="text"
                                            inputmode="numeric"
                                            placeholder=lang.pick("AAAA-MM-JJ", "YYYY-MM-DD")
                                            id=published_field_id
                                            class="search-input"
                                            prop:value=move || edit_published.get()
                                            on:input=move |ev| edit_published.set(event_target_value(&ev))
                                        />
                                    </div>
                                </div>
                                <div class="form-row">
                                    <div class="form-group form-group-grow">
                                        <label for=languages_field_id.clone() class="form-label">
                                            {lang.pick("Langues :", "Languages:")}
                                        </label>
                                        <input
                                            type="text"
                                            id=languages_field_id
                                            class="search-input"
                                            aria-describedby=languages_hint_id.clone()
                                            prop:value=move || edit_languages.get()
                                            on:input=move |ev| edit_languages.set(event_target_value(&ev))
                                        />
                                        <p id=languages_hint_id class="form-hint">
                                            {lang.pick(
                                                "Codes ISO séparés par des virgules (fr, en).",
                                                "ISO codes separated by commas (en, fr).",
                                            )}
                                        </p>
                                    </div>
                                    <div class="form-group form-group-grow">
                                        <label for=isbn_field_id.clone() class="form-label">"ISBN :"</label>
                                        <input
                                            type="text"
                                            inputmode="numeric"
                                            id=isbn_field_id
                                            class="search-input"
                                            prop:value=move || edit_isbn.get()
                                            on:input=move |ev| edit_isbn.set(event_target_value(&ev))
                                        />
                                    </div>
                                </div>
                                <div class="form-group">
                                    <label for=description_field_id.clone() class="form-label">
                                        {lang.pick("Résumé :", "Summary:")}
                                    </label>
                                    <textarea
                                        id=description_field_id
                                        class="search-input"
                                        rows="4"
                                        prop:value=move || edit_description.get()
                                        on:input=move |ev| edit_description.set(event_target_value(&ev))
                                    ></textarea>
                                </div>
                                <div class="edit-actions">
                                    <button
                                        type="button"
                                        class="btn btn-primary btn-save-metadata"
                                        prop:disabled=move || saving.get()
                                        on:click=save
                                    >
                                        {lang.pick("Enregistrer", "Save")}
                                    </button>
                                    <button type="button" class="btn btn-ghost" on:click=cancel_edit>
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
