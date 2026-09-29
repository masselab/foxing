use crate::browser::window;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct SortOption {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

#[island]
pub fn SortSelect(aria_label: String, options: Vec<SortOption>) -> impl IntoView {
    let navigate = move |event| {
        let target = event_target_value(&event);
        if let Some(window) = window() {
            let _ = window.location().set_href(&target);
        }
    };

    let rendered = options
        .into_iter()
        .map(|option| view! { <option value=option.value selected=option.selected>{option.label}</option> })
        .collect_view();

    view! {
        <select id="sort-select" class="sort-select" aria-label=aria_label on:change=navigate>
            {rendered}
        </select>
    }
}
