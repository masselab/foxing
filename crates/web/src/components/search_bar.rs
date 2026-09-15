use leptos::prelude::*;

#[island]
pub fn SearchBar(initial_query: Option<String>) -> impl IntoView {
    let default_val = initial_query.unwrap_or_default();
    let has_initial = !default_val.is_empty();
    let (query, set_query) = signal(default_val.clone());

    let clear_style = if has_initial {
        "display: inline-flex"
    } else {
        "display: none"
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
                    placeholder="Rechercher par titre ou auteur..."
                    aria-label="Rechercher des ebooks par titre ou auteur"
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
                    aria-label="Effacer la recherche"
                    title="Effacer la recherche"
                >
                    <span aria-hidden="true">"✕"</span>
                </button>
                <button type="submit" class="btn-search" aria-label="Lancer la recherche" title="Rechercher (Entrée)">
                    <kbd class="kbd-hint">"↵"</kbd>
                </button>
            </form>
        </div>
    }
}
