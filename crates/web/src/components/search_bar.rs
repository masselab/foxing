use leptos::prelude::*;

#[island]
pub fn SearchBar(initial_query: Option<String>) -> impl IntoView {
    let default_val = initial_query.unwrap_or_default();
    let (query, set_query) = signal(default_val.clone());

    view! {
        <div class="search-island">
            <form method="GET" action="/" class="search-form" role="search">
                <span class="search-icon" aria-hidden="true">"🔍"</span>
                <input
                    type="search"
                    name="q"
                    class="search-input"
                    placeholder="Rechercher par titre ou auteur..."
                    aria-label="Rechercher des ebooks par titre ou auteur"
                    value=default_val
                    prop:value=move || query.get()
                    on:input=move |ev| {
                        set_query.set(event_target_value(&ev));
                    }
                />
                <button type="submit" class="btn-search" aria-label="Lancer la recherche" title="Rechercher (Entrée)">
                    <kbd class="kbd-hint">"↵"</kbd>
                </button>
            </form>
        </div>
    }
}
