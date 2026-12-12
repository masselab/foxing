use crate::browser::window;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct SortOption {
    pub value: String,
    pub label: String,
    pub selected: bool,
    #[serde(default)]
    pub group: Option<String>,
}

#[island]
pub fn SortSelect(id: String, aria_label: String, options: Vec<SortOption>) -> impl IntoView {
    let navigate = move |event| {
        let target = event_target_value(&event);
        if let Some(window) = window() {
            let _ = window.location().set_href(&target);
        }
    };

    let mut groups: Vec<(Option<String>, Vec<SortOption>)> = Vec::new();
    for option in options {
        match groups.last_mut() {
            Some((group, members)) if *group == option.group => members.push(option),
            _ => groups.push((option.group.clone(), vec![option])),
        }
    }
    let rendered = groups
        .into_iter()
        .map(|(group, members)| {
            let members = members
                .into_iter()
                .map(|option| view! { <option value=option.value selected=option.selected>{option.label}</option> })
                .collect_view();
            match group {
                Some(label) => view! { <optgroup label=label>{members}</optgroup> }.into_any(),
                None => members.into_any(),
            }
        })
        .collect_view();

    view! {
        <select id=id class="sort-select" aria-label=aria_label on:change=navigate>
            {rendered}
        </select>
    }
}
