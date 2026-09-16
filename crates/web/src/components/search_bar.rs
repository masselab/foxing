use crate::i18n::Language;
use leptos::prelude::*;

#[island]
pub fn SearchBar(
    initial_query: Option<String>,
    #[prop(optional)] lang: Option<Language>,
) -> impl IntoView {
    let lang = lang.unwrap_or_default();
    let default_val = initial_query.unwrap_or_default();
    let has_initial = !default_val.is_empty();
    let (query, set_query) = signal(default_val.clone());

    let clear_style = if has_initial {
        "display: inline-flex"
    } else {
        "display: none"
    };

    let placeholder = lang.search_placeholder();
    let search_aria = if lang == Language::Fr {
        "Rechercher des ebooks par titre ou auteur"
    } else {
        "Search ebooks by title or author"
    };

    let clear_aria = if lang == Language::Fr {
        "Effacer la recherche"
    } else {
        "Clear search"
    };

    let submit_aria = if lang == Language::Fr {
        "Lancer la recherche"
    } else {
        "Submit search"
    };

    view! {
        <div class="search-island">
            <form method="GET" action="/" class="search-form" role="search">
                <span class="search-icon" aria-hidden="true">"🔍"</span>
                <input
                    type="search"
                    name="q"
                    id="search-input"
                    class="search-input"
                    placeholder=placeholder
                    aria-label=search_aria
                    autocomplete="off"
                    value=default_val
                    prop:value=move || query.get()
                    on:input=move |ev| {
                        set_query.set(event_target_value(&ev));
                    }
                />
                <button
                    type="button"
                    id="search-clear-btn"
                    class="btn-search-clear"
                    style=clear_style
                    aria-label=clear_aria
                    title=clear_aria
                >
                    <span aria-hidden="true">"✕"</span>
                </button>
                <button type="submit" class="btn-search" aria-label=submit_aria title=submit_aria>
                    <kbd class="kbd-hint">"↵"</kbd>
                </button>
            </form>
        </div>
    }
}
