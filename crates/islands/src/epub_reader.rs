use crate::browser::{document, open_modal, store_value, stored_value};
use crate::http::get_json;
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use crate::pagination::{page_at_progress, Layout, PagedChapter};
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

    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Dark => lang.pick("Sombre", "Dark"),
            Self::Sepia => lang.pick("Sépia", "Sepia"),
            Self::Light => lang.pick("Clair", "Light"),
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
    layout: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
struct Prefs {
    theme: ReaderTheme,
    font: u32,
    layout: Layout,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: ReaderTheme::Dark,
            font: DEFAULT_FONT,
            layout: Layout::Paged,
        }
    }
}

#[derive(Clone)]
enum Landing {
    Start,
    End,
    Progress(f64),
    Anchor(String),
}

fn load_prefs() -> Prefs {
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
    let layout = stored
        .layout
        .as_deref()
        .and_then(Layout::from_code)
        .unwrap_or(Layout::Paged);
    Prefs {
        theme,
        font,
        layout,
    }
}

fn save_prefs(chosen: Prefs) {
    let prefs = StoredPrefs {
        theme: Some(chosen.theme.code().to_string()),
        font: Some(chosen.font),
        layout: Some(chosen.layout.code().to_string()),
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
    let prefs = RwSignal::new(Prefs::default());
    let leaf = RwSignal::new(0_usize);
    let leaves = RwSignal::new(1_usize);
    let landing = StoredValue::new(Landing::Start);
    let dimmed = RwSignal::new(false);
    let swipe_origin = StoredValue::new(None::<SwipeStart>);
    let frame_listeners = StoredValue::new_local(Vec::<(&'static str, js_sys::Function)>::new());
    let frame = NodeRef::<leptos::html::Iframe>::new();
    let display_dialog = NodeRef::<leptos::html::Dialog>::new();
    let frame_generation = StoredValue::new(0_u64);

    let chapter_url = StoredValue::new({
        let file_id = file_id.clone();
        let view_id = view_id.clone();
        move |chapter: usize, chosen: Prefs, turn: u64, anchor: Option<&str>| {
            let fragment = anchor
                .map(|anchor| format!("#{anchor}"))
                .unwrap_or_default();
            format!(
                "/api/books/{file_id}/chapter-html/{chapter}?theme={}&font={}&view={view_id}&turn={turn}{fragment}",
                chosen.theme.code(),
                chosen.font
            )
        }
    });
    let initial_frame_src =
        chapter_url.with_value(|url| url(initial_page, Prefs::default(), 0, None));
    let position_url = format!("/api/books/{file_id}/reader-position/{view_id}");

    let frame_document = move || {
        frame
            .get_untracked()
            .and_then(|element| element.content_document())
    };
    let is_paged = move || prefs.get_untracked().layout == Layout::Paged;

    let load_chapter = move |arrival: Landing| {
        let anchor = match &arrival {
            Landing::Anchor(anchor) => Some(anchor.clone()),
            _ => None,
        };
        landing.set_value(arrival);
        frame_generation.update_value(|generation| *generation += 1);
        let turn = frame_generation.get_value();
        let url = chapter_url.with_value(|url| {
            url(
                page.get_untracked(),
                prefs.get_untracked(),
                turn,
                anchor.as_deref(),
            )
        });
        dimmed.set(true);
        if let Some(element) = frame.get_untracked() {
            element.set_src(&url);
        }
    };
    let progress = move || {
        let last = leaves.get_untracked().saturating_sub(1);
        if last == 0 {
            0.0
        } else {
            leaf.get_untracked() as f64 / last as f64
        }
    };
    let reload_keeping_place = move || load_chapter(Landing::Progress(progress()));
    let change_prefs = move |update: &dyn Fn(&mut Prefs)| {
        let mut chosen = prefs.get_untracked();
        update(&mut chosen);
        if chosen != prefs.get_untracked() {
            prefs.set(chosen);
            save_prefs(chosen);
            reload_keeping_place();
        }
    };

    Effect::new(move |_| {
        let saved = load_prefs();
        if saved != prefs.get_untracked() {
            prefs.set(saved);
            load_chapter(Landing::Start);
        }
    });

    let go_to = move |target: isize, arrival: Landing| {
        if target >= 0 && (target as usize) < total_pages {
            page.set(target as usize);
            load_chapter(arrival);
        }
    };
    let show_leaf = move |chapter: &PagedChapter, target: usize| {
        let pages = chapter.pages();
        let target = target.min(pages.saturating_sub(1));
        leaves.set(pages);
        leaf.set(target);
        chapter.show(target);
    };
    let step = move |direction: isize| {
        let chapter = frame_document()
            .filter(|_| is_paged() && !dimmed.get_untracked())
            .map(PagedChapter::current);
        if let Some(chapter) = chapter {
            let target = leaf.get_untracked() as isize + direction;
            if target >= 0 && (target as usize) < chapter.pages() {
                show_leaf(&chapter, target as usize);
                return;
            }
        }
        let arrival = if direction < 0 && is_paged() {
            Landing::End
        } else {
            Landing::Start
        };
        go_to(page.get_untracked() as isize + direction, arrival);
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
            step(direction);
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
            step(direction);
        }
    };
    let follow_tap = move |event: &web_sys::MouseEvent| {
        if !is_paged() {
            return;
        }
        let direction = frame_document()
            .map(PagedChapter::current)
            .and_then(|chapter| chapter.tapped_direction(event));
        if let Some(direction) = direction {
            step(direction);
        }
    };

    let listen_inside_frame = move || {
        let Some(document) = frame_document() else {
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
        let click =
            Closure::<dyn Fn(web_sys::MouseEvent)>::new(move |event: web_sys::MouseEvent| {
                follow_tap(&event)
            });
        frame_listeners.set_value(vec![
            ("touchstart", touch_start.into_js_value().unchecked_into()),
            ("touchend", touch_end.into_js_value().unchecked_into()),
            ("keydown", key_down.into_js_value().unchecked_into()),
            ("click", click.into_js_value().unchecked_into()),
        ]);
        listen_inside_frame();
    });

    let paginate = move |arrival: Landing| {
        let Some(chapter) = frame_document().and_then(PagedChapter::lay_out) else {
            return;
        };
        let pages = chapter.pages();
        let target = match arrival {
            Landing::Start => 0,
            Landing::End => pages.saturating_sub(1),
            Landing::Progress(progress) => page_at_progress(progress, pages),
            Landing::Anchor(anchor) => chapter.page_of_anchor(&anchor).unwrap_or(0),
        };
        show_leaf(&chapter, target);
    };

    let follow_frame = move |_| {
        let arrival = landing.get_value();
        landing.set_value(Landing::Start);
        if is_paged() {
            paginate(arrival);
        } else {
            leaf.set(0);
            leaves.set(1);
        }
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

    let previous_step = move |_| step(-1);
    let next_step = move |_| step(1);

    let cycle_theme = move |_| change_prefs(&|chosen| chosen.theme = chosen.theme.next());
    let zoom_in = move |_| {
        change_prefs(&|chosen| {
            if chosen.font + FONT_STEP <= MAX_FONT {
                chosen.font += FONT_STEP;
            }
        })
    };
    let zoom_out = move |_| {
        change_prefs(&|chosen| {
            if chosen.font >= MIN_FONT + FONT_STEP {
                chosen.font -= FONT_STEP;
            }
        })
    };
    let choose_layout = move |layout: Layout| change_prefs(&move |chosen| chosen.layout = layout);

    Effect::new(move |_| {
        window_event_listener(ev::keydown, move |event| follow_key(&event));
        window_event_listener(ev::resize, move |_| {
            if !is_paged() || dimmed.get_untracked() {
                return;
            }
            let kept = progress();
            if let Some(chapter) = frame_document().map(PagedChapter::current) {
                show_leaf(&chapter, page_at_progress(kept, chapter.pages()));
            }
        });
    });

    let swipe_start = move |event: ev::TouchEvent| begin_swipe(&event);
    let swipe_end = move |event: ev::TouchEvent| finish_swipe(&event);

    let position = move || format!("{} / {}", page.get() + 1, total_pages);
    let viewport_class = move || {
        format!(
            "epub-viewport theme-{} layout-{}",
            prefs.get().theme.code(),
            prefs.get().layout.code()
        )
    };
    let leaf_label = move || format!("{} / {}", leaf.get() + 1, leaves.get());
    let show_leaf_label = move || prefs.get().layout == Layout::Paged && leaves.get() > 1;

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
            load_chapter(entry.anchor.map_or(Landing::Start, Landing::Anchor));
        }
    };
    let paper_class = Signal::derive(move || format!("theme-{}", prefs.get().theme.code()));

    let open_display = move |_| {
        if let Some(dialog) = display_dialog.get_untracked() {
            open_modal(&dialog);
        }
    };
    let close_display = move || {
        if let Some(dialog) = display_dialog.get_untracked() {
            dialog.close();
        }
    };
    let display_backdrop = move |event: ev::MouseEvent| {
        if event.target() == event.current_target() {
            close_display();
        }
    };
    let display_dialog_class =
        move || format!("reader-display-dialog theme-{}", prefs.get().theme.code());
    let layout_pressed = move |layout: Layout| move || (prefs.get().layout == layout).to_string();

    let back = lang.pick("Bibliothèque", "Library");
    let previous_word = lang.pick("Précédent", "Previous");
    let next_word = lang.pick("Suivant", "Next");
    let download_word = lang.pick("Télécharger", "Download");
    let display_word = lang.pick("Affichage", "Display");
    let theme_word = lang.pick("Thème", "Theme");
    let size_word = lang.pick("Taille du texte", "Text size");
    let layout_word = lang.pick("Mise en page", "Layout");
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
                <button type="button" id="prev-btn" class="btn btn-ghost" aria-label=previous_word title=previous_word on:click=previous_step>"←"</button>
                <span id="chapter-label" class="chapter-indicator">{position}</span>
                <button type="button" id="next-btn" class="btn btn-ghost" aria-label=next_word title=next_word on:click=next_step>"→"</button>
                <button
                    type="button"
                    id="display-btn"
                    class="btn btn-ghost reader-display-trigger"
                    aria-label=display_word
                    title=display_word
                    aria-haspopup="dialog"
                    on:click=open_display
                >
                    <span aria-hidden="true">"Aa"</span>
                </button>
                <a
                    href=language_href
                    id="reader-language-switch"
                    class="btn btn-ghost"
                    aria-label=lang.pick("EN – Passer en anglais", "FR – Switch to French")
                    title=lang.pick("Passer en anglais", "Switch to French")
                >
                    <span>{lang.pick("EN", "FR")}</span>
                </a>
                <a href=download_url class="btn btn-primary" download aria-label=download_word>
                    <Icon name=IconName::Download />
                    <span class="btn-reader-dl-text">{format!(" {download_word}")}</span>
                </a>
            </div>
            <dialog
                class=display_dialog_class
                aria-labelledby="reader-display-title"
                node_ref=display_dialog
                on:click=display_backdrop
            >
                <div class="reader-display-panel">
                    <div class="modal-header reader-toc-header">
                        <h2 id="reader-display-title" class="modal-title">{display_word}</h2>
                        <button type="button" class="btn-modal-close" aria-label=lang.pick("Fermer", "Close") on:click=move |_| close_display()>
                            <Icon name=IconName::Close />
                        </button>
                    </div>
                    <div class="reader-display-row">
                        <span class="reader-display-label">{layout_word}</span>
                        <div class="reader-segmented" role="group" aria-label=layout_word>
                            <button type="button" id="layout-paged" aria-pressed=layout_pressed(Layout::Paged) on:click=move |_| choose_layout(Layout::Paged)>
                                {lang.pick("Pages", "Pages")}
                            </button>
                            <button type="button" id="layout-scrolled" aria-pressed=layout_pressed(Layout::Scrolled) on:click=move |_| choose_layout(Layout::Scrolled)>
                                {lang.pick("Défilement", "Scroll")}
                            </button>
                        </div>
                    </div>
                    <div class="reader-display-row">
                        <span class="reader-display-label">{theme_word}</span>
                        <button type="button" id="theme-btn" class="btn btn-ghost reader-display-value" aria-label=move || format!("{theme_word} – {}", prefs.get().theme.label(lang)) title=theme_word on:click=cycle_theme>
                            {move || {
                                let icon = match prefs.get().theme {
                                    ReaderTheme::Dark => IconName::ThemeDark,
                                    _ => IconName::ThemeLight,
                                };
                                view! { <Icon name=icon /> }
                            }}
                            <span>{move || prefs.get().theme.label(lang)}</span>
                        </button>
                    </div>
                    <div class="reader-display-row">
                        <span class="reader-display-label">{size_word}</span>
                        <div class="reader-segmented" role="group" aria-label=size_word>
                            <button type="button" id="zoom-out-btn" on:click=zoom_out><span aria-hidden="true">"A-"</span><span class="visually-hidden">{lang.pick("Texte plus petit", "Smaller text")}</span></button>
                            <span class="reader-display-size">{move || format!("{} px", prefs.get().font)}</span>
                            <button type="button" id="zoom-in-btn" on:click=zoom_in><span aria-hidden="true">"A+"</span><span class="visually-hidden">{lang.pick("Texte plus grand", "Larger text")}</span></button>
                        </div>
                    </div>
                </div>
            </dialog>
        </header>
        <main id="main" tabindex="-1" class="reader-main">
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
                <span
                    id="reader-leaf-label"
                    class="reader-leaf-indicator"
                    hidden=move || !show_leaf_label()
                    aria-label=move || format!("{} {}", lang.pick("Page dans le chapitre", "Page in chapter"), leaf_label())
                >
                    {move || show_leaf_label().then(leaf_label)}
                </span>
            </div>
        </main>
        <nav class="reader-bottom-bar" aria-label="Navigation">
            <button
                type="button"
                id="prev-bottom-btn"
                class="btn btn-ghost reader-nav-btn"
                aria-label=previous_word
                on:click=previous_step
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
                on:click=next_step
            >
                {next_word}
                <span aria-hidden="true">" →"</span>
            </button>
        </nav>
    }
}
