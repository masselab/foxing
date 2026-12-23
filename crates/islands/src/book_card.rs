use crate::browser::{alert, open_modal};
use crate::bus;
use crate::http::{patch_json, post_empty, put_json};
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use crate::online_lookup::{cover_preview_url, Candidate, OnlineLookup};
use crate::problem::author_or_none;
use crate::reading_status::{load_reading_status, ReadingStatusChips, StatusLoad};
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

pub fn filter_url(pairs: &[(&str, &str)]) -> String {
    format!(
        "/?{}",
        form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs)
            .finish()
    )
}

#[component]
fn ChipRow(label: &'static str, chips: Vec<(String, String, Option<String>)>) -> impl IntoView {
    let chips = chips
        .into_iter()
        .map(|(href, text, lang)| {
            view! {
                <li>
                    <a class="chip chip-sm" href=href lang=lang>{text}</a>
                </li>
            }
        })
        .collect_view();
    view! {
        <div class="modal-meta modal-tags">
            <span class="meta-label">{label}</span>
            <ul class="tag-list">{chips}</ul>
        </div>
    }
}

fn series_number(lang: Lang, index: f64) -> String {
    let number = if index.fract() == 0.0 {
        format!("{index:.0}")
    } else {
        index.to_string()
    };
    with_decimal_separator(lang, number)
}

fn with_decimal_separator(lang: Lang, number: String) -> String {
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

#[component]
fn MetaRow(
    label: &'static str,
    value: String,
    #[prop(optional)] href: Option<String>,
) -> impl IntoView {
    let value = match href {
        Some(href) => view! { <a class="meta-value meta-link" href=href>{value}</a> }.into_any(),
        None => view! { <span class="meta-value">{value}</span> }.into_any(),
    };
    view! {
        <p class="modal-meta">
            <span class="meta-label">{label}</span>
            {value}
        </p>
    }
}

#[component]
fn TextField(
    id: String,
    label: &'static str,
    value: RwSignal<String>,
    #[prop(optional)] hint: Option<&'static str>,
    #[prop(optional)] required: bool,
    #[prop(optional)] inputmode: Option<&'static str>,
    #[prop(optional)] placeholder: Option<&'static str>,
    #[prop(default = "form-group")] class: &'static str,
) -> impl IntoView {
    let hint_id = format!("{id}-hint");
    let described_by = hint.map(|_| hint_id.clone());
    view! {
        <div class=class>
            <label for=id.clone() class="form-label">{label}</label>
            <input
                type="text"
                id=id
                class="search-input"
                required=required
                inputmode=inputmode
                placeholder=placeholder
                aria-describedby=described_by
                prop:value=move || value.get()
                on:input=move |ev| value.set(event_target_value(&ev))
            />
            {hint.map(|hint| view! { <p id=hint_id class="form-hint">{hint}</p> })}
        </div>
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

#[derive(Serialize)]
struct ChosenCover {
    source: String,
    reference: String,
}

#[derive(Deserialize)]
struct CoverApplied {}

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

fn human_size(bytes: u64, lang: Lang) -> String {
    if bytes > 1_048_576 {
        let megabytes = format!("{:.1}", bytes as f64 / 1_048_576.0);
        format!(
            "{} {}",
            with_decimal_separator(lang, megabytes),
            lang.pick("Mo", "MB")
        )
    } else if bytes > 1024 {
        let kilobytes = (bytes as f64 / 1024.0).round() as u64;
        format!("{kilobytes} {}", lang.pick("Ko", "KB"))
    } else {
        format!("{bytes} {}", lang.pick("o", "B"))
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
                        compress.set(CompressState::Done(human_size(summary.bytes_saved, lang)))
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
    let send_aria = {
        let send_label = send_label.clone();
        move || format!("{} – {}", send_label(), title.get())
    };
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
    let shown_author = move || author.with(|author| author_or_none(lang, author).to_string());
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
    let content_lang = move || {
        publication
            .get()
            .languages
            .first()
            .map(|language| language.code.clone())
    };
    let edit_publisher = RwSignal::new(String::new());
    let edit_published = RwSignal::new(String::new());
    let edit_languages = RwSignal::new(String::new());
    let edit_isbn = RwSignal::new(String::new());
    let pending_cover = RwSignal::new(None::<(String, String)>);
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
    let reading_load = RwSignal::new(StatusLoad::NotLoaded);
    let reading_status = RwSignal::new(None::<String>);
    let status_book_id = StoredValue::new(book.id.clone());
    let open_details = move |_: leptos::ev::MouseEvent| {
        close_delete_confirm();
        load_reading_status(
            status_book_id.get_value(),
            reading_load,
            reading_status,
            lang,
        );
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
        pending_cover.set(None);
        editing.set(false);
    };

    let fill_from_candidate = Callback::new(move |candidate: Candidate| {
        let fill = |field: RwSignal<String>, value: Option<String>| {
            if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
                field.set(value);
            }
        };
        fill(edit_description, candidate.description.clone());
        fill(edit_publisher, candidate.publisher.clone());
        fill(edit_published, candidate.published.clone());
        fill(edit_isbn, candidate.isbn.clone());
        fill(
            edit_languages,
            (!candidate.languages.is_empty()).then(|| candidate.languages.join(", ")),
        );
        pending_cover.set(
            candidate
                .cover
                .clone()
                .map(|cover| (candidate.source.clone(), cover)),
        );
    });

    let has_cover = RwSignal::new(book.has_cover);
    let cover_broken = RwSignal::new(false);
    let cover_version = RwSignal::new(0_u32);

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
        if new_author.is_empty() && !author.with_untracked(String::is_empty) {
            alert(lang.pick(
                "L'auteur ne peut pas être vide.",
                "The author cannot be empty.",
            ));
            return;
        }
        saving.set(true);
        let url = format!("/api/books/{book_id}");
        let cover_url = format!("/api/books/{book_id}/cover");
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
                    if let Some((source, reference)) = pending_cover.get_untracked() {
                        let cover_failure = lang.pick(
                            "La couverture n'a pas pu être enregistrée",
                            "The cover could not be saved",
                        );
                        let chosen = ChosenCover { source, reference };
                        match put_json::<_, CoverApplied>(&cover_url, &chosen, cover_failure).await
                        {
                            Ok(CoverApplied {}) => {
                                has_cover.set(true);
                                cover_broken.set(false);
                                cover_version.update(|version| *version += 1);
                            }
                            Err(refused) => alert(&refused.explained(lang, cover_failure)),
                        }
                        pending_cover.set(None);
                    }
                    editing.set(false);
                }
                Err(refused) => alert(&refused.explained(lang, failure)),
            }
            saving.set(false);
        });
    };

    let cover_image = NodeRef::<leptos::html::Img>::new();
    Effect::new(move |_| {
        if let Some(image) = cover_image.get() {
            if image.complete() && image.natural_width() == 0 {
                cover_broken.set(true);
            }
        }
    });
    let show_cover = move || has_cover.get() && !cover_broken.get();
    let cover_base = format!("/api/covers/{}", book.id);
    let cover_url = move || match cover_version.get() {
        0 => cover_base.clone(),
        version => format!("{cover_base}?v={version}"),
    };
    let card_cover_url = cover_url.clone();
    let cover = view! {
        <Show
            when=show_cover
            fallback=move || view! {
                <span class="placeholder-cover">
                    <span class="placeholder-title">{move || title.get()}</span>
                    <span class="placeholder-author">{shown_author}</span>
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
    let modal_cover_alt = move || match lang {
        Lang::Fr => format!("Couverture de {}", title.get()),
        Lang::En => format!("Cover of {}", title.get()),
    };
    let keep_current_cover = move |_| pending_cover.set(None);
    let pending_cover_view = move || {
        pending_cover.get().map(|(source, reference)| {
            view! {
                <figure class="modal-pending-cover">
                    <img
                        src=cover_preview_url(&source, &reference)
                        alt=lang.pick("Nouvelle couverture proposée", "Proposed new cover")
                        class="modal-cover"
                    />
                    <figcaption class="form-hint">
                        {lang.pick("Nouvelle couverture, appliquée à l'enregistrement.", "New cover, applied on save.")}
                    </figcaption>
                    <button type="button" class="btn btn-ghost btn-sm" on:click=keep_current_cover>
                        {lang.pick("Garder l'actuelle", "Keep the current one")}
                    </button>
                </figure>
            }
        })
    };
    let modal_cover = view! {
        <Show
            when=show_cover
            fallback=move || view! {
                <div class="modal-placeholder-cover">
                    <span class="placeholder-title">{move || title.get()}</span>
                    <span class="placeholder-author">{shown_author}</span>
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
                <p class="synopsis-text" lang=content_lang>{text}</p>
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
    let author_links = move || {
        author_names
            .get()
            .into_iter()
            .enumerate()
            .map(|(position, name)| {
                let href = filter_url(&[("author", &name)]);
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
            view! { <MetaRow label=credit_label(lang, &credit.role) value=credit.name.clone() /> }
        })
        .collect::<Vec<_>>();
    let description_field_id = format!("edit-desc-{}", book.id);
    let series_field_id = format!("edit-series-{}", book.id);
    let series_index_field_id = format!("edit-series-index-{}", book.id);
    let tags_field_id = format!("edit-tags-{}", book.id);
    let publisher_field_id = format!("edit-publisher-{}", book.id);
    let published_field_id = format!("edit-published-{}", book.id);
    let languages_field_id = format!("edit-languages-{}", book.id);
    let isbn_field_id = format!("edit-isbn-{}", book.id);
    let publication_rows = move || {
        let current = publication.get();
        let publisher = current.publisher.map(|name| {
            let href = filter_url(&[("publisher", &name)]);
            view! { <MetaRow label=lang.pick("Éditeur : ", "Publisher: ") value=name href=href /> }
        });
        let published = current.published.map(|date| {
            view! { <MetaRow label=lang.pick("Publication : ", "Published: ") value=date /> }
        });
        let languages = (!current.languages.is_empty()).then(|| {
            let chips = current
                .languages
                .into_iter()
                .map(|language| {
                    (
                        filter_url(&[("language", &language.code)]),
                        language.name,
                        Some(language.code),
                    )
                })
                .collect();
            view! { <ChipRow label=lang.pick("Langues : ", "Languages: ") chips=chips /> }
        });
        let isbn = current
            .isbn
            .map(|isbn| view! { <MetaRow label=lang.pick("ISBN : ", "ISBN: ") value=isbn /> });
        view! { {publisher} {published} {languages} {isbn} }
    };
    let series_row = move || {
        series.get().map(|current| {
            view! {
                <MetaRow
                    label=lang.pick("Série : ", "Series: ")
                    value=series_line(lang, &current)
                    href=filter_url(&[("sort", "series"), ("series", &current.name)])
                />
            }
        })
    };
    let tag_row = move || {
        let current = tags.get();
        (!current.is_empty()).then(|| {
            let chips = current
                .into_iter()
                .map(|tag| (filter_url(&[("tag", &tag)]), tag, None))
                .collect();
            view! { <ChipRow label=lang.pick("Tags : ", "Tags: ") chips=chips /> }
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
            <button type="button" class="cover-wrapper" on:click=open_details tabindex="-1" aria-hidden="true">
                {cover}
            </button>
            <div class="book-details">
                <h3 class="book-title" title=move || title.get()>
                    <button type="button" class="book-title-button" on:click=open_details>
                        <span class="book-title-text" lang=content_lang>{move || title.get()}</span>
                    </button>
                </h3>
                <p class="book-author">{shown_author}</p>
                {card_series}
                <p class="book-formats">{formats_line}</p>
            </div>
            <dialog id=modal_id class="book-modal-dialog" aria-labelledby=modal_title_id.clone() node_ref=dialog on:click=close_on_backdrop>
                <div class="modal-card">
                    <div class="modal-header">
                        <h3 id=modal_title_id.clone() class="modal-title" lang=content_lang>{move || title.get()}</h3>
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
                        <div class="modal-media">
                            <div hidden=move || pending_cover.with(Option::is_some)>{modal_cover}</div>
                            {pending_cover_view}
                        </div>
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
                                    <span class="meta-value">
                                        {author_links}
                                        <Show when=move || author_names.with(Vec::is_empty)>
                                            {lang.pick("Sans auteur", "No author")}
                                        </Show>
                                    </span>
                                </p>
                                {credit_rows}
                                {series_row}
                                {tag_row}
                                {publication_rows}
                                <MetaRow
                                    label=lang.pick("Ajouté le : ", "Added: ")
                                    value=book.added_on.clone()
                                />
                                <ReadingStatusChips
                                    book_id=book.id.clone()
                                    load=reading_load
                                    status=reading_status
                                    lang=lang
                                />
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
                                <TextField
                                    id=author_field_id
                                    label=lang.pick("Auteurs :", "Authors:")
                                    value=edit_author
                                    required=!book.author.is_empty()
                                    hint=lang.pick(
                                        "Séparez plusieurs auteurs par « & ».",
                                        "Separate several authors with \"&\".",
                                    )
                                />
                                <OnlineLookup
                                    lang=lang
                                    title=edit_title
                                    author=edit_author
                                    on_pick=fill_from_candidate
                                    reset=Signal::derive(move || !editing.get())
                                />
                                <div class="form-row">
                                    <TextField
                                        id=series_field_id
                                        label=lang.pick("Série :", "Series:")
                                        value=edit_series
                                        class="form-group form-group-grow"
                                    />
                                    <TextField
                                        id=series_index_field_id
                                        label=lang.pick("Numéro :", "Number:")
                                        value=edit_series_index
                                        inputmode="decimal"
                                        class="form-group form-group-narrow"
                                    />
                                </div>
                                <TextField
                                    id=tags_field_id
                                    label=lang.pick("Tags :", "Tags:")
                                    value=edit_tags
                                    hint=lang.pick("Séparez les tags par des virgules.", "Separate tags with commas.")
                                />
                                <div class="form-row">
                                    <TextField
                                        id=publisher_field_id
                                        label=lang.pick("Éditeur :", "Publisher:")
                                        value=edit_publisher
                                        class="form-group form-group-grow"
                                    />
                                    <TextField
                                        id=published_field_id
                                        label=lang.pick("Date :", "Date:")
                                        value=edit_published
                                        inputmode="numeric"
                                        placeholder=lang.pick("AAAA-MM-JJ", "YYYY-MM-DD")
                                        class="form-group form-group-date"
                                    />
                                </div>
                                <div class="form-row">
                                    <TextField
                                        id=languages_field_id
                                        label=lang.pick("Langues :", "Languages:")
                                        value=edit_languages
                                        hint=lang.pick(
                                            "Codes ISO séparés par des virgules (fr, en).",
                                            "ISO codes separated by commas (en, fr).",
                                        )
                                        class="form-group form-group-grow"
                                    />
                                    <TextField
                                        id=isbn_field_id
                                        label="ISBN :"
                                        value=edit_isbn
                                        inputmode="numeric"
                                        class="form-group form-group-grow"
                                    />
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_use_each_language_units_and_decimal_separator() {
        assert_eq!(human_size(1_572_864, Lang::Fr), "1,5 Mo");
        assert_eq!(human_size(1_572_864, Lang::En), "1.5 MB");
        assert_eq!(human_size(20_480, Lang::Fr), "20 Ko");
        assert_eq!(human_size(20_480, Lang::En), "20 KB");
        assert_eq!(human_size(512, Lang::Fr), "512 o");
        assert_eq!(human_size(512, Lang::En), "512 B");
    }

    #[test]
    fn series_numbers_use_the_decimal_separator_of_the_language() {
        assert_eq!(series_number(Lang::Fr, 2.5), "2,5");
        assert_eq!(series_number(Lang::En, 2.5), "2.5");
        assert_eq!(series_number(Lang::Fr, 3.0), "3");
    }
}
