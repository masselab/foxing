use crate::i18n::Language;
use domain::BookSummary;
use leptos::prelude::*;

#[component]
pub fn BookModal(
    book: BookSummary,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
    let modal_id = format!("modal-{}", book.id);
    let title = book.title.clone();
    let author = book.author_name.clone();
    let date_str = book.created_at.format("%d/%m/%Y").to_string();

    let cover_view = if book.cover_path.is_some() {
        let cover_url = format!("/api/covers/{}", book.id);
        let img_alt = format!("Couverture de {}", title);
        view! {
            <img src={cover_url} alt={img_alt} class="modal-cover" loading="lazy" />
        }
        .into_any()
    } else {
        view! {
            <div class="modal-placeholder-cover">
                <span class="icon" aria-hidden="true">"📖"</span>
                <span class="format-badge">"EBOOK"</span>
            </div>
        }
        .into_any()
    };

    let read_word = lang.read();
    let dl_word = lang.download();
    let opt_word = lang.optimize();
    let send_word = lang.send_to_device();
    let edit_word = lang.edit();
    let save_word = lang.save();
    let cancel_word = lang.cancel();

    let action_links = book
        .file_ids
        .iter()
        .zip(book.formats.iter())
        .map(|(file_id, format)| {
            let read_url = format!("/reader/{file_id}");
            let download_url = format!("/api/books/{file_id}/download");
            let label = format.to_string();
            let read_aria = format!("{} {} ({})", read_word, title, label);
            let dl_aria = format!("{} {} ({})", dl_word, title, label);
            let send_aria = format!("{} {}", send_word, title);
            let escaped_title = title.replace('\'', "\\'");
            view! {
                <div class="modal-file-action-row" style="display: flex; gap: 0.5rem; flex-wrap: wrap; align-items: center;">
                    <a href={read_url} class="btn btn-primary btn-read-modal" aria-label={read_aria}>
                        <span aria-hidden="true">"📖 "</span>
                        {format!("{} ({})", read_word, label)}
                    </a>
                    <a href={download_url} class="btn btn-ghost btn-download-modal" download aria-label={dl_aria}>
                        <span aria-hidden="true">"📥 "</span>
                        {format!("{} ({})", dl_word, label)}
                    </a>
                    <button
                        type="button"
                        class="btn btn-ghost btn-sm btn-compress-modal"
                        onclick={format!("compressBookFile('{file_id}', this)")}
                        title={opt_word}
                    >
                        <span aria-hidden="true">"🗜️ "</span>
                        {opt_word}
                    </button>
                    <button
                        type="button"
                        class="btn btn-ghost btn-sm btn-send-modal"
                        onclick={format!("sendBookToDevice('{file_id}', '{escaped_title}', this)")}
                        aria-label={send_aria}
                        title={send_word}
                    >
                        <span aria-hidden="true">"📱 "</span>
                        {send_word}
                    </button>
                </div>
            }
        })
        .collect::<Vec<_>>();

    let cleaned_desc = book
        .description
        .as_deref()
        .map(domain::clean_html_description)
        .filter(|d| !d.is_empty());

    let description_view = if let Some(ref desc) = cleaned_desc {
        view! {
            <div class="modal-synopsis">
                <h4>{lang.synopsis_label()}</h4>
                <p class="synopsis-text">{desc.clone()}</p>
            </div>
        }
        .into_any()
    } else {
        view! {
            <div class="modal-synopsis modal-synopsis-empty">
                <p>{lang.synopsis_empty()}</p>
            </div>
        }
        .into_any()
    };

    let close_script = format!("document.getElementById('{modal_id}').close()");

    view! {
        <dialog id={modal_id} class="book-modal-dialog" onclick="if (event.target === this) this.close()">
            <div class="modal-card">
                <div class="modal-header">
                    <h3 class="modal-title">{title.clone()}</h3>
                    <div class="modal-header-actions" style="display: flex; align-items: center; gap: 0.5rem;">
                        <button
                            type="button"
                            class="btn btn-ghost btn-sm btn-edit-toggle"
                            onclick={format!("toggleBookEdit('{}')", book.id)}
                            aria-label={edit_word}
                            title={edit_word}
                        >
                            <span aria-hidden="true">"✏️ "</span>
                            {edit_word}
                        </button>
                        <button
                            type="button"
                            class="btn-modal-close"
                            onclick={close_script}
                            aria-label={lang.close()}
                            title={lang.close()}
                        >
                            <span aria-hidden="true">"✕"</span>
                            <kbd class="kbd-hint">"Échap"</kbd>
                        </button>
                    </div>
                </div>
                <div class="modal-body">
                    <div class="modal-media">
                        {cover_view}
                    </div>
                    <div class="modal-info">
                        <div id={format!("modal-view-{}", book.id)} class="modal-view-pane">
                            <p class="modal-meta">
                                <span class="meta-label">{lang.author_label()}</span>
                                <span class="meta-value">{author.clone()}</span>
                            </p>
                            <p class="modal-meta">
                                <span class="meta-label">{lang.added_label()}</span>
                                <span class="meta-value">{date_str}</span>
                            </p>
                            {description_view}
                            <div class="modal-actions">
                                {action_links}
                            </div>
                        </div>
                        <div id={format!("modal-edit-{}", book.id)} class="modal-edit-pane" style="display: none; flex-direction: column; gap: 0.85rem;">
                            <div class="form-group" style="display: flex; flex-direction: column; gap: 0.35rem;">
                                <label for={format!("edit-title-{}", book.id)} class="form-label" style="font-size: 0.875rem; font-weight: 600; color: var(--md-sys-color-on-surface-variant);">{lang.title_field()}</label>
                                <input
                                    type="text"
                                    id={format!("edit-title-{}", book.id)}
                                    value={title}
                                    class="search-input"
                                    style="width: 100%; border-radius: var(--md-sys-shape-corner-medium); border: 1px solid var(--md-sys-color-outline-variant); background: var(--md-sys-color-surface-container); color: var(--md-sys-color-on-surface); padding: 0.6rem 0.85rem; font-size: 1rem;"
                                    required
                                />
                            </div>
                            <div class="form-group" style="display: flex; flex-direction: column; gap: 0.35rem;">
                                <label for={format!("edit-author-{}", book.id)} class="form-label" style="font-size: 0.875rem; font-weight: 600; color: var(--md-sys-color-on-surface-variant);">{lang.author_field()}</label>
                                <input
                                    type="text"
                                    id={format!("edit-author-{}", book.id)}
                                    value={author}
                                    class="search-input"
                                    style="width: 100%; border-radius: var(--md-sys-shape-corner-medium); border: 1px solid var(--md-sys-color-outline-variant); background: var(--md-sys-color-surface-container); color: var(--md-sys-color-on-surface); padding: 0.6rem 0.85rem; font-size: 1rem;"
                                    required
                                />
                            </div>
                            <div class="form-group" style="display: flex; flex-direction: column; gap: 0.35rem;">
                                <label for={format!("edit-desc-{}", book.id)} class="form-label" style="font-size: 0.875rem; font-weight: 600; color: var(--md-sys-color-on-surface-variant);">{lang.synopsis_field()}</label>
                                <textarea
                                    id={format!("edit-desc-{}", book.id)}
                                    class="search-input"
                                    rows="4"
                                    style="width: 100%; border-radius: var(--md-sys-shape-corner-medium); border: 1px solid var(--md-sys-color-outline-variant); background: var(--md-sys-color-surface-container); color: var(--md-sys-color-on-surface); padding: 0.6rem 0.85rem; font-size: 1rem; resize: vertical;"
                                >{cleaned_desc.unwrap_or_default()}</textarea>
                            </div>
                            <div class="edit-actions" style="display: flex; gap: 0.75rem; align-items: center; margin-top: 0.5rem;">
                                <button
                                    type="button"
                                    class="btn btn-primary"
                                    onclick={format!("saveBookMetadata('{}')", book.id)}
                                    style="min-height: 44px;"
                                >
                                    <span aria-hidden="true">"💾 "</span>
                                    {save_word}
                                </button>
                                <button
                                    type="button"
                                    class="btn btn-ghost"
                                    onclick={format!("toggleBookEdit('{}')", book.id)}
                                    style="min-height: 44px;"
                                >
                                    {cancel_word}
                                </button>
                            </div>
                        </div>
                    </div>
                </div>
            </div>
        </dialog>
    }
}
