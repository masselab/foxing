use crate::browser::{document, store_value, stored_value};
use crate::http::get_json;
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use crate::reader_contents::{current_item, ContentsDrawer, TocItem};
use leptos::ev;
use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

const STORAGE_KEY: &str = "foxing-reader-prefs";
const MIN_FONT: u32 = 12;
const MAX_FONT: u32 = 32;
const FONT_STEP: u32 = 2;
const DEFAULT_FONT: u32 = 18;
const SWIPE_MIN_DISTANCE: f64 = 50.0;
const SWIPE_HORIZONTAL_BIAS: f64 = 1.5;
const SWIPE_MAX_MILLIS: f64 = 800.0;

#[derive(Clone, Copy)]
struct SwipeStart {
    x: f64,
    y: f64,
    at: f64,
}

fn swipe_direction(start: SwipeStart, end_x: f64, end_y: f64, now: f64) -> Option<isize> {
    let delta_x = end_x - start.x;
    let delta_y = end_y - start.y;
    let quick = now - start.at <= SWIPE_MAX_MILLIS;
    let horizontal =
        delta_x.abs() > SWIPE_MIN_DISTANCE && delta_x.abs() > delta_y.abs() * SWIPE_HORIZONTAL_BIAS;
    (quick && horizontal).then_some(if delta_x < 0.0 { 1 } else { -1 })
}

fn key_direction(key: &str) -> Option<isize> {
    match key {
        "ArrowLeft" => Some(-1),
        "ArrowRight" => Some(1),
        _ => None,
    }
}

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

#[derive(Deserialize)]
struct ReaderPosition {
    page: usize,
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
    let theme = stored
        .theme
        .as_deref()
        .and_then(ReaderTheme::from_code)
        .unwrap_or(ReaderTheme::Dark);
    let font = stored
        .font
        .filter(|size| (MIN_FONT..=MAX_FONT).contains(size))
        .unwrap_or(DEFAULT_FONT);
    (theme, font)
}

fn save_prefs(theme: ReaderTheme, font: u32) {
    let prefs = StoredPrefs {
        theme: Some(theme.code().to_string()),
        font: Some(font),
    };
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
    view_id: String,
    contents: Vec<TocItem>,
) -> impl IntoView {
    let page = RwSignal::new(initial_page);
    let theme = RwSignal::new(ReaderTheme::Dark);
    let font = RwSignal::new(DEFAULT_FONT);
    let dimmed = RwSignal::new(false);
    let swipe_origin = StoredValue::new(None::<SwipeStart>);
    let frame_listeners = StoredValue::new_local(Vec::<(&'static str, js_sys::Function)>::new());
    let frame = NodeRef::<leptos::html::Iframe>::new();
    let frame_generation = StoredValue::new(0_u64);

    let chapter_url = StoredValue::new({
        let file_id = file_id.clone();
        let view_id = view_id.clone();
        move |chapter: usize,
              chosen_theme: ReaderTheme,
              size: u32,
              turn: u64,
              anchor: Option<&str>| {
            let fragment = anchor
                .map(|anchor| format!("#{anchor}"))
                .unwrap_or_default();
            format!(
                "/api/books/{file_id}/chapter-html/{chapter}?theme={}&font={size}&view={view_id}&turn={turn}{fragment}",
                chosen_theme.code()
            )
        }
    });
    let initial_frame_src =
        chapter_url.with_value(|url| url(initial_page, ReaderTheme::Dark, DEFAULT_FONT, 0, None));
    let position_url = format!("/api/books/{file_id}/reader-position/{view_id}");

    let show_chapter_at = move |anchor: Option<&str>| {
        frame_generation.update_value(|generation| *generation += 1);
        let turn = frame_generation.get_value();
        let url = chapter_url.with_value(|url| {
            url(
                page.get_untracked(),
                theme.get_untracked(),
                font.get_untracked(),
                turn,
                anchor,
            )
        });
        dimmed.set(true);
        if let Some(element) = frame.get_untracked() {
            element.set_src(&url);
        }
    };
    let show_chapter = move || show_chapter_at(None);

    Effect::new(move |_| {
        let (saved_theme, saved_font) = load_prefs();
        if (saved_theme, saved_font) != (theme.get_untracked(), font.get_untracked()) {
            theme.set(saved_theme);
            font.set(saved_font);
            show_chapter();
        }
    });

    let go_to = move |target: isize| {
        if target >= 0 && (target as usize) < total_pages {
            page.set(target as usize);
            show_chapter();
        }
    };
    let begin_swipe = move |event: &web_sys::TouchEvent| {
        let single = event.touches().length() == 1;
        let start = event
            .changed_touches()
            .item(0)
            .filter(|_| single)
            .map(|touch| SwipeStart {
                x: f64::from(touch.client_x()),
                y: f64::from(touch.client_y()),
                at: js_sys::Date::now(),
            });
        swipe_origin.set_value(start);
    };
    let finish_swipe = move |event: &web_sys::TouchEvent| {
        let Some(start) = swipe_origin.get_value() else {
            return;
        };
        swipe_origin.set_value(None);
        if event.touches().length() > 0 {
            return;
        }
        let Some(touch) = event.changed_touches().item(0) else {
            return;
        };
        let end = (f64::from(touch.client_x()), f64::from(touch.client_y()));
        if let Some(direction) = swipe_direction(start, end.0, end.1, js_sys::Date::now()) {
            go_to(page.get_untracked() as isize + direction);
        }
    };
    let follow_key = move |event: &web_sys::KeyboardEvent| {
        let dialog_open = document()
            .and_then(|page| page.query_selector("dialog[open]").ok().flatten())
            .is_some();
        if dialog_open {
            return;
        }
        if let Some(direction) = key_direction(&event.key()) {
            go_to(page.get_untracked() as isize + direction);
        }
    };

    let listen_inside_frame = move || {
        let Some(document) = frame
            .get_untracked()
            .and_then(|element| element.content_document())
        else {
            return;
        };
        frame_listeners.with_value(|listeners| {
            for (name, listener) in listeners {
                let _ = document.add_event_listener_with_callback(name, listener);
            }
        });
    };

    Effect::new(move |_| {
        let touch_start =
            Closure::<dyn Fn(web_sys::TouchEvent)>::new(move |event: web_sys::TouchEvent| {
                begin_swipe(&event)
            });
        let touch_end =
            Closure::<dyn Fn(web_sys::TouchEvent)>::new(move |event: web_sys::TouchEvent| {
                finish_swipe(&event)
            });
        let key_down =
            Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |event: web_sys::KeyboardEvent| {
                follow_key(&event)
            });
        frame_listeners.set_value(vec![
            ("touchstart", touch_start.into_js_value().unchecked_into()),
            ("touchend", touch_end.into_js_value().unchecked_into()),
            ("keydown", key_down.into_js_value().unchecked_into()),
        ]);
        listen_inside_frame();
    });

    let follow_frame = move |_| {
        dimmed.set(false);
        listen_inside_frame();
        let generation = frame_generation.get_value();
        let position_url = position_url.clone();
        spawn_local(async move {
            let Ok(position) = get_json::<ReaderPosition>(&position_url, "").await else {
                return;
            };
            let current = frame_generation.try_get_value() == Some(generation);
            if current && position.page < total_pages && position.page != page.get_untracked() {
                page.set(position.page);
            }
        });
    };

    let previous_chapter = move |_| go_to(page.get_untracked() as isize - 1);
    let next_chapter = move |_| go_to(page.get_untracked() as isize + 1);

    let cycle_theme = move |_| {
        let next = theme.get_untracked().next();
        theme.set(next);
        save_prefs(next, font.get_untracked());
        show_chapter();
    };
    let zoom_in = move |_| {
        let size = font.get_untracked();
        if size + FONT_STEP <= MAX_FONT {
            font.set(size + FONT_STEP);
            save_prefs(theme.get_untracked(), size + FONT_STEP);
            show_chapter();
        }
    };
    let zoom_out = move |_| {
        let size = font.get_untracked();
        if size >= MIN_FONT + FONT_STEP {
            font.set(size - FONT_STEP);
            save_prefs(theme.get_untracked(), size - FONT_STEP);
            show_chapter();
        }
    };

    Effect::new(move |_| {
        window_event_listener(ev::keydown, move |event| follow_key(&event));
    });

    let swipe_start = move |event: ev::TouchEvent| begin_swipe(&event);
    let swipe_end = move |event: ev::TouchEvent| finish_swipe(&event);

    let position = move || format!("{} / {}", page.get() + 1, total_pages);
    let viewport_class = move || format!("epub-viewport theme-{}", theme.get().code());

    let has_contents = !contents.is_empty();
    let toc = StoredValue::new(contents.clone());
    let picked = RwSignal::new(None::<usize>);
    let contents_requests = RwSignal::new(0_u64);
    let contents_word = lang.pick("Sommaire", "Contents");
    let current_entry = Signal::derive(move || {
        let current = page.get();
        toc.with_value(|items| {
            picked
                .get()
                .filter(|index| {
                    items
                        .get(*index)
                        .is_some_and(|item| item.position == current)
                })
                .or_else(|| current_item(items, current))
        })
    });
    let open_entry = move |index: usize| {
        let Some(entry) = toc.with_value(|items| items.get(index).cloned()) else {
            return;
        };
        if entry.position < total_pages {
            picked.set(Some(index));
            page.set(entry.position);
            show_chapter_at(entry.anchor.as_deref());
        }
    };
    let paper_class = Signal::derive(move || format!("theme-{}", theme.get().code()));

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
                {has_contents.then(|| view! {
                    <ContentsDrawer
                        items=contents.clone()
                        lang=lang
                        current=current_entry
                        on_open=move |_| {}
                        on_pick=open_entry
                        paper_class=paper_class
                        open_requests=contents_requests
                    />
                })}
                <button type="button" id="prev-btn" class="btn btn-ghost" aria-label=previous_word title=previous_word on:click=previous_chapter>"←"</button>
                <span id="chapter-label" class="chapter-indicator">{position}</span>
                <button type="button" id="next-btn" class="btn btn-ghost" aria-label=next_word title=next_word on:click=next_chapter>"→"</button>
                <button type="button" id="theme-btn" class="btn btn-ghost" aria-label=lang.pick("Thème", "Theme") title=lang.pick("Thème", "Theme") on:click=cycle_theme><Icon name=IconName::ThemeDark /></button>
                <button type="button" id="zoom-out-btn" class="btn btn-ghost" aria-label="A-" on:click=zoom_out>"A-"</button>
                <button type="button" id="zoom-in-btn" class="btn btn-ghost" aria-label="A+" on:click=zoom_in>"A+"</button>
                <a
                    href=language_href
                    id="reader-language-switch"
                    class="btn btn-ghost"
                    aria-label=lang.pick("Passer en anglais", "Switch to French")
                    title=lang.pick("Passer en anglais", "Switch to French")
                >
                    <span>{lang.pick("EN", "FR")}</span>
                </a>
                <a href=download_url class="btn btn-primary" download aria-label=download_word>
                    <Icon name=IconName::Download />
                    <span class="btn-reader-dl-text">{format!(" {download_word}")}</span>
                </a>
            </div>
        </header>
        <main class="reader-main">
            <div id="epub-viewport" class=viewport_class on:touchstart=swipe_start on:touchend=swipe_end>
                <iframe
                    id="epub-frame"
                    node_ref=frame
                    src=initial_frame_src
                    class="reader-viewer-frame"
                    title=lang.pick("Lecteur EPUB", "EPUB reader")
                    sandbox="allow-same-origin"
                    referrerpolicy="no-referrer"
                    class:is-dimmed=move || dimmed.get()
                    on:load=follow_frame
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
            {if has_contents {
                view! {
                    <button
                        type="button"
                        id="chapter-label-bottom"
                        class="btn btn-ghost chapter-indicator reader-toc-bottom-trigger"
                        aria-label=move || format!("{contents_word} ({})", position())
                        aria-haspopup="dialog"
                        on:click=move |_| contents_requests.update(|count| *count += 1)
                    >
                        <Icon name=IconName::Contents />
                        <span>{position}</span>
                    </button>
                }
                .into_any()
            } else {
                view! { <span id="chapter-label-bottom" class="chapter-indicator">{position}</span> }.into_any()
            }}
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
