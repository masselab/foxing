use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use leptos::prelude::*;
use web_sys::HtmlInputElement;

fn chosen_file_name(input: &HtmlInputElement) -> Option<String> {
    input
        .files()
        .and_then(|files| files.get(0))
        .map(|file| file.name())
}

#[island]
pub fn FilePicker(lang: Lang, input_id: String, name: String, accept: String) -> impl IntoView {
    let chosen = RwSignal::new(None::<String>);
    let on_change = move |event: leptos::ev::Event| {
        chosen.set(chosen_file_name(&event_target::<HtmlInputElement>(&event)));
    };
    let shown_name = move || {
        chosen.get().unwrap_or_else(|| {
            lang.pick("Aucun fichier choisi", "No file chosen")
                .to_string()
        })
    };

    let label_for = input_id.clone();

    view! {
        <label class="file-picker" for=label_for>
            <input
                type="file"
                id=input_id
                name=name
                accept=accept
                required
                class="file-picker-input"
                on:change=on_change
            />
            <span class="btn btn-secondary file-picker-button">
                <Icon name=IconName::Add />
                <span>{lang.pick("Choisir un fichier", "Choose a file")}</span>
            </span>
            <span class="file-picker-name" class:file-picker-name-empty=move || chosen.get().is_none()>
                {shown_name}
            </span>
        </label>
    }
}
