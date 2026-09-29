use crate::browser::confirm;
use leptos::prelude::*;

#[island]
pub fn DeleteButton(message: String, label: String, class: String, aria_label: Option<String>) -> impl IntoView {
    let hydrated = RwSignal::new(false);
    Effect::new(move |_| hydrated.set(true));

    let confirm_first = move |event: leptos::ev::MouseEvent| {
        if !confirm(&message) {
            event.prevent_default();
        }
    };

    view! {
        <button type="submit" class=class aria-label=aria_label disabled=move || !hydrated.get() on:click=confirm_first>
            <span aria-hidden="true">"🗑️ "</span>
            {label}
        </button>
    }
}
