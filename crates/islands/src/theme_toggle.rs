use crate::browser::{document_element, store_value, stored_value};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

const STORAGE_KEY: &str = "calibre-theme";
const THEME_ATTRIBUTE: &str = "data-theme";

#[derive(Clone, Copy, PartialEq)]
enum Theme {
    Dark,
    Light,
    Black,
}

impl Theme {
    fn from_stored(value: Option<String>) -> Self {
        match value.as_deref() {
            Some("light") => Self::Light,
            Some("black") => Self::Black,
            _ => Self::Dark,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Black => "black",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Dark => "🌙",
            Self::Light => "☀️",
            Self::Black => "🌑",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Black,
            Self::Black => Self::Dark,
        }
    }

    fn apply_to_document(self) {
        let Some(root) = document_element() else {
            return;
        };
        let _ = match self {
            Self::Dark => root.remove_attribute(THEME_ATTRIBUTE),
            other => root.set_attribute(THEME_ATTRIBUTE, other.code()),
        };
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ThemeLabels {
    pub title: String,
    pub dark: String,
    pub light: String,
    pub black: String,
}

impl ThemeLabels {
    fn for_theme(&self, theme: Theme) -> String {
        match theme {
            Theme::Dark => self.dark.clone(),
            Theme::Light => self.light.clone(),
            Theme::Black => self.black.clone(),
        }
    }
}

#[island]
pub fn ThemeToggle(labels: ThemeLabels) -> impl IntoView {
    let theme = RwSignal::new(Theme::Dark);
    Effect::new(move |_| theme.set(Theme::from_stored(stored_value(STORAGE_KEY))));

    let cycle = move |_| {
        let next = theme.get_untracked().next();
        next.apply_to_document();
        store_value(STORAGE_KEY, next.code());
        theme.set(next);
    };

    let title = labels.title.clone();
    let aria_label = labels.title.clone();
    view! {
        <button
            type="button"
            id="global-theme-toggle"
            class="btn btn-ghost btn-settings"
            aria-label=aria_label
            title=title
            on:click=cycle
        >
            <span id="theme-toggle-icon" aria-hidden="true">{move || theme.get().icon()}</span>
            <span id="theme-toggle-label">{move || labels.for_theme(theme.get())}</span>
        </button>
    }
}
