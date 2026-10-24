use crate::browser::{store_value, stored_value};
use crate::lang::Lang;
use leptos::ev;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

const STORAGE_KEY: &str = "foxing-reader-prefs";
const MIN_FONT: u32 = 12;
const MAX_FONT: u32 = 32;
const FONT_STEP: u32 = 2;
const DEFAULT_FONT: u32 = 18;
const SWIPE_MIN_DISTANCE: f64 = 50.0;
const SWIPE_HORIZONTAL_BIAS: f64 = 1.5;

#[derive(Clone, Copy, PartialEq)]
enum ReaderTheme {
    Dark,
    Sepia,
    Light,
}

impl ReaderTheme {
    fn code(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Sepia => "sepia",
            Self::Light => "light",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "dark" => Some(Self::Dark),
            "sepia" => Some(Self::Sepia),
            "light" => Some(Self::Light),
            _ => None,
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Dark => Self::Sepia,
            Self::Sepia => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
struct StoredPrefs {
    theme: Option<String>,
    font: Option<u32>,
}

fn load_prefs() -> (ReaderTheme, u32) {
    let stored: StoredPrefs = stored_value(STORAGE_KEY)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let theme = stored.theme.as_deref().and_then(ReaderTheme::from_code).unwrap_or(ReaderTheme::Dark);
    let font = stored.font.filter(|size| (MIN_FONT..=MAX_FONT).contains(size)).unwrap_or(DEFAULT_FONT);
    (theme, font)
}

fn save_prefs(theme: ReaderTheme, font: u32) {
    let prefs = StoredPrefs { theme: Some(theme.code().to_string()), font: Some(font) };
    if let Ok(raw) = serde_json::to_string(&prefs) {
        store_value(STORAGE_KEY, &raw);
    }
}

#[island]
pub fn EpubReader(
    file_id: String,
    initial_page: usize,
    total_pages: usize,
    title: String,
    author: String,
    lang: Lang,
    language_href: String,
) -> impl IntoView {
    let page = RwSignal::new(initial_page);
    let theme = RwSignal::new(ReaderTheme::Dark);
    let font = RwSignal::new(DEFAULT_FONT);
    let dimmed = RwSignal::new(false);
    let swipe_origin = StoredValue::new((0.0_f64, 0.0_f64));

    Effect::new(move |_| {
        let (saved_theme, saved_font) = load_prefs();
        theme.set(saved_theme);
        font.set(saved_font);
    });

    let chapter_url = {
        let file_id = file_id.clone();
        move || {
            format!(
                "/api/books/{file_id}/chapter-html/{}?theme={}&font={}",
                page.get(),
                theme.get().code(),
                font.get()
            )
        }
    };

    Effect::new({
        let chapter_url = chapter_url.clone();
        move |previous: Option<String>| {
            let url = chapter_url();
            if previous.is_some_and(|known| known != url) {
                dimmed.set(true);
            }
            url
        }
    });

    let go_to = move |target: isize| {
        if target >= 0 && (target as usize) < total_pages {
            page.set(target as usize);
        }
    };
    let previous_chapter = move |_| go_to(page.get_untracked() as isize - 1);
    let next_chapter = move |_| go_to(page.get_untracked() as isize + 1);

    let cycle_theme = move |_| {
        let next = theme.get_untracked().next();
        theme.set(next);
        save_prefs(next, font.get_untracked());
    };
    let zoom_in = move |_| {
        let size = font.get_untracked();
        if size + FONT_STEP <= MAX_FONT {
            font.set(size + FONT_STEP);
            save_prefs(theme.get_untracked(), size + FONT_STEP);
        }
    };
    let zoom_out = move |_| {
        let size = font.get_untracked();
        if size >= MIN_FONT + FONT_STEP {
            font.set(size - FONT_STEP);
            save_prefs(theme.get_untracked(), size - FONT_STEP);
        }
    };

    Effect::new(move |_| {
        window_event_listener(ev::keydown, move |event| match event.key().as_str() {
            "ArrowLeft" => go_to(page.get_untracked() as isize - 1),
            "ArrowRight" => go_to(page.get_untracked() as isize + 1),
            _ => {}
        });
    });

    let swipe_start = move |event: ev::TouchEvent| {
        if let Some(touch) = event.changed_touches().item(0) {
            swipe_origin.set_value((f64::from(touch.client_x()), f64::from(touch.client_y())));
        }
    };
    let swipe_end = move |event: ev::TouchEvent| {
        let Some(touch) = event.changed_touches().item(0) else { return };
        let (start_x, start_y) = swipe_origin.get_value();
        let delta_x = f64::from(touch.client_x()) - start_x;
        let delta_y = f64::from(touch.client_y()) - start_y;
        if delta_x.abs() > SWIPE_MIN_DISTANCE && delta_x.abs() > delta_y.abs() * SWIPE_HORIZONTAL_BIAS {
            let direction = if delta_x < 0.0 { 1 } else { -1 };
            go_to(page.get_untracked() as isize + direction);
        }
    };

    let position = move || format!("{} / {}", page.get() + 1, total_pages);
    let viewport_class = move || format!("epub-viewport theme-{}", theme.get().code());
    let frame_opacity = move || if dimmed.get() { "0.35" } else { "1" };

    let back = lang.pick("Bibliothèque", "Library");
    let previous_word = lang.pick("Précédent", "Previous");
    let next_word = lang.pick("Suivant", "Next");
    let download_word = lang.pick("Télécharger", "Download");
    let download_url = format!("/api/books/{file_id}/download");

    view! {
        <header class="reader-header">
            <div class="reader-title-group">
                <a href="/" class="btn btn-ghost" aria-label=back>
                    <span aria-hidden="true">"← "</span>
                    <span class="btn-reader-back-text">{back}</span>
                </a>
                <div class="reader-heading">
                    <h1 class="reader-book-title">{title}</h1>
                    <p class="reader-book-author">{author}</p>
                </div>
            </div>
            <div class="reader-controls">
                <button type="button" id="prev-btn" class="btn btn-ghost" aria-label=previous_word title=previous_word on:click=previous_chapter>"←"</button>
                <span id="chapter-label" class="chapter-indicator">{position}</span>
                <button type="button" id="next-btn" class="btn btn-ghost" aria-label=next_word title=next_word on:click=next_chapter>"→"</button>
                <button type="button" id="theme-btn" class="btn btn-ghost" aria-label=lang.pick("Thème", "Theme") title=lang.pick("Thème", "Theme") on:click=cycle_theme>"🎨"</button>
                <button type="button" id="zoom-out-btn" class="btn btn-ghost" aria-label="A-" on:click=zoom_out>"A-"</button>
                <button type="button" id="zoom-in-btn" class="btn btn-ghost" aria-label="A+" on:click=zoom_in>"A+"</button>
                <a
                    href=language_href
                    id="reader-language-switch"
                    class="btn btn-ghost"
                    aria-label=lang.pick("Passer en anglais", "Switch to French")
                    title=lang.pick("Passer en anglais", "Switch to French")
                >
                    <span aria-hidden="true">"🌐"</span>
                    <span>{lang.pick("EN", "FR")}</span>
                </a>
                <a href=download_url class="btn btn-primary" download aria-label=download_word>
                    <span aria-hidden="true">"📥"</span>
                    <span class="btn-reader-dl-text">{format!(" {download_word}")}</span>
                </a>
            </div>
        </header>
        <main class="reader-main">
            <div id="epub-viewport" class=viewport_class on:touchstart=swipe_start on:touchend=swipe_end>
                <iframe
                    id="epub-frame"
                    src=chapter_url
                    class="reader-viewer-frame"
                    title=lang.pick("Lecteur EPUB", "EPUB reader")
                    sandbox=""
                    referrerpolicy="no-referrer"
                    style:opacity=frame_opacity
                    on:load=move |_| dimmed.set(false)
                ></iframe>
            </div>
        </main>
        <nav class="reader-bottom-bar" aria-label="Navigation">
            <button
                type="button"
                id="prev-bottom-btn"
                class="btn btn-ghost reader-nav-btn"
                aria-label=previous_word
                on:click=previous_chapter
            >
                <span aria-hidden="true">"← "</span>
                {previous_word}
            </button>
            <span id="chapter-label-bottom" class="chapter-indicator">{position}</span>
            <button
                type="button"
                id="next-bottom-btn"
                class="btn btn-primary reader-nav-btn"
                aria-label=next_word
                on:click=next_chapter
            >
                {next_word}
                <span aria-hidden="true">" →"</span>
            </button>
        </nav>
    }
}
