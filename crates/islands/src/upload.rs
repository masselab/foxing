use crate::browser::document;
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;

const FILE_INPUT_ID: &str = "hidden-file-input";

fn carries_files(event: &web_sys::DragEvent) -> bool {
    event.data_transfer().is_some_and(|transfer| {
        transfer
            .types()
            .includes(&wasm_bindgen::JsValue::from_str("Files"), 0)
    })
}

#[island]
pub fn UploadDropzone(lang: Lang) -> impl IntoView {
    let drag_depth = RwSignal::new(0_i32);
    let input = NodeRef::<leptos::html::Input>::new();
    let form = NodeRef::<leptos::html::Form>::new();
    let uploading = RwSignal::new(None::<u32>);

    let submit_selected_files = move || {
        let count = input
            .get_untracked()
            .and_then(|input| input.files())
            .map_or(0, |files| files.length());
        if count > 0 {
            if let Some(form) = form.get_untracked() {
                uploading.set(Some(count));
                let _ = form.submit();
            }
        }
    };

    Effect::new(move |_| {
        window_event_listener(ev::dragenter, move |event| {
            if carries_files(&event) {
                event.prevent_default();
                drag_depth.update(|depth| *depth += 1);
            }
        });
        window_event_listener(ev::dragover, move |event| {
            if carries_files(&event) {
                event.prevent_default();
            }
        });
        window_event_listener(ev::dragleave, move |event| {
            if carries_files(&event) {
                event.prevent_default();
                drag_depth.update(|depth| *depth = (*depth - 1).max(0));
            }
        });
        window_event_listener(ev::drop, move |event| {
            if !carries_files(&event) {
                return;
            }
            event.prevent_default();
            drag_depth.set(0);
            let dropped = event.data_transfer().and_then(|transfer| transfer.files());
            let files = dropped.filter(|files| files.length() > 0);
            if let (Some(files), Some(input)) = (files, input.get_untracked()) {
                input.set_files(Some(&files));
                submit_selected_files();
            }
        });
    });

    let overlay_hidden = move || drag_depth.get() == 0 && uploading.get().is_none();
    let is_uploading = move || uploading.get().is_some();
    let upload_status = move || match uploading.get() {
        Some(1) => lang
            .pick("Envoi d'un fichier…", "Uploading 1 file…")
            .to_string(),
        Some(count) => match lang {
            Lang::Fr => format!("Envoi de {count} fichiers…"),
            Lang::En => format!("Uploading {count} files…"),
        },
        None => String::new(),
    };

    view! {
        <div id="upload-dropzone" class="dropzone-overlay" hidden=overlay_hidden aria-busy=move || is_uploading().then_some("true")>
            <div class="dropzone-modal">
                <span class="dropzone-icon"><Icon name=IconName::Upload /></span>
                <p id="upload-status" role="status" class="dropzone-title" hidden=move || !is_uploading()>{upload_status}</p>
                <h3 class="dropzone-title" hidden=is_uploading>{lang.pick("Déposez vos ebooks ici", "Drop your ebooks here")}</h3>
                <p class="dropzone-desc" hidden=is_uploading>
                    {lang.pick(
                        "Formats EPUB ou PDF acceptés • Importation automatique",
                        "EPUB or PDF formats accepted • Automatic import",
                    )}
                </p>
                <span class="dropzone-pill" hidden=is_uploading>
                    {lang.pick("Relâchez pour ajouter à votre bibliothèque", "Release to add to your library")}
                </span>
            </div>
        </div>
        <form action="/api/books/upload" method="post" enctype="multipart/form-data" class="hidden-form" node_ref=form>
            <input
                type="file"
                id=FILE_INPUT_ID
                name="file"
                accept=".epub,.pdf"
                multiple
                required
                node_ref=input
                aria-label=lang.pick(
                    "Sélectionner des ebooks (EPUB ou PDF)",
                    "Select ebook files (EPUB or PDF)",
                )
                on:change=move |_| submit_selected_files()
            />
        </form>
    }
}

#[island]
pub fn AddBookButton(lang: Lang, class: String, hint: Option<String>) -> impl IntoView {
    let open_file_picker = move |_| {
        let picker = document()
            .and_then(|document| document.get_element_by_id(FILE_INPUT_ID))
            .and_then(|element| element.dyn_into::<HtmlInputElement>().ok());
        if let Some(picker) = picker {
            picker.click();
        }
    };
    let label = lang.pick("Ajouter un livre", "Add book");

    view! {
        <button type="button" class=class aria-label=label title=hint on:click=open_file_picker>
            <Icon name=IconName::Add />
            <span class="add-book-label">{label}</span>
        </button>
    }
}
