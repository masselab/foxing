use leptos::prelude::*;

#[island]
pub fn SearchBar() -> impl IntoView {
    let (query, set_query) = signal(String::new());

    view! {
        <div class="search-island">
            <form method="GET" action="/" class="search-form">
                <input
                    type="search"
                    name="q"
                    class="search-input"
                    placeholder="Rechercher un livre ou un auteur..."
                    aria-label="Rechercher des ebooks par titre ou auteur"
                    prop:value=move || query.get()
                    on:input=move |ev| {
                        set_query.set(event_target_value(&ev));
                    }
                />
                <button type="submit" class="btn-search" aria-label="Lancer la recherche">
                    "🔍"
                </button>
            </form>
        </div>
    }
}
