use crate::browser::{current_path_and_query, document, window};
use crate::http::{get_html_fragment, FragmentFailure};
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use crate::rehydrate::{replace_swapped_islands, CATALOG_SECTION_ID};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::time::Duration;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{AbortController, HtmlTemplateElement, Url};

const DEBOUNCE: Duration = Duration::from_millis(200);
const SEARCHING_CLASS: &str = "is-searching";
const LOGIN_PATH: &str = "/login";

fn location_params() -> Option<web_sys::UrlSearchParams> {
    let search = window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()
}

fn fragment_query(query: &str) -> Option<String> {
    let current = location_params()?;
    let params = web_sys::UrlSearchParams::new().ok()?;
    let query = query.trim();
    if !query.is_empty() {
        params.set("q", query);
    }
    for kept in [
        "format",
        "sort",
        "author",
        "series",
        "tag",
        "language",
        "publisher",
        "shelf",
    ] {
        if let Some(value) = current
            .get(kept)
            .filter(|value| !value.is_empty() && value != "all")
        {
            params.set(kept, &value);
        }
    }
    Some(params.to_string().into())
}

fn with_query(target: &str, query: &str, origin: &str) -> Option<String> {
    let url = Url::new_with_base(target, origin).ok()?;
    let params = url.search_params();
    let query = query.trim();
    if query.is_empty() {
        params.delete("q");
    } else {
        params.set("q", query);
    }
    let search: String = params.to_string().into();
    let suffix = if search.is_empty() {
        String::new()
    } else {
        format!("?{search}")
    };
    Some(format!("{}{suffix}", url.pathname()))
}

fn rewrite_attribute(selector: &str, attribute: &str, query: &str, origin: &str) {
    let Some(document) = document() else { return };
    let Ok(elements) = document.query_selector_all(selector) else {
        return;
    };
    for index in 0..elements.length() {
        let Some(element) = elements
            .item(index)
            .and_then(|node| node.dyn_into::<web_sys::Element>().ok())
        else {
            continue;
        };
        let Some(current) = element.get_attribute(attribute) else {
            continue;
        };
        if let Some(rewritten) = with_query(&current, query, origin) {
            let _ = element.set_attribute(attribute, &rewritten);
        }
    }
}

fn sync_address_bar_and_links(query: &str) {
    let Some(window) = window() else { return };
    let Ok(origin) = window.location().origin() else {
        return;
    };
    let Ok(pathname) = window.location().pathname() else {
        return;
    };
    let Some(params) = location_params() else {
        return;
    };
    let trimmed = query.trim();
    params.delete("page");
    if trimmed.is_empty() {
        params.delete("q");
    } else {
        params.set("q", trimmed);
    }
    let search: String = params.to_string().into();
    let address = if search.is_empty() {
        pathname
    } else {
        format!("{pathname}?{search}")
    };
    if let Ok(history) = window.history() {
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&address));
    }
    rewrite_attribute(".filter-chips a", "href", query, &origin);
    rewrite_attribute("select.sort-select option", "value", query, &origin);
}

fn redirect_to_login() {
    let (Some(window), Some(current)) = (window(), current_path_and_query()) else {
        return;
    };
    let next: String = js_sys::encode_uri_component(&current).into();
    let _ = window
        .location()
        .assign(&format!("{LOGIN_PATH}?next={next}"));
}

fn swap_catalog_section(html: &str) -> Option<()> {
    let document = document()?;
    let template = document
        .create_element("template")
        .ok()?
        .dyn_into::<HtmlTemplateElement>()
        .ok()?;
    template.set_inner_html(html.trim());
    let fresh = template.content().get_element_by_id(CATALOG_SECTION_ID)?;
    let current = document.get_element_by_id(CATALOG_SECTION_ID)?;
    current.replace_with_with_node_1(&fresh).ok()?;
    replace_swapped_islands(&fresh);
    Some(())
}

fn mark_searching(searching: bool) {
    let Some(section) = document().and_then(|d| d.get_element_by_id(CATALOG_SECTION_ID)) else {
        return;
    };
    let classes = section.class_list();
    let _ = if searching {
        classes.add_1(SEARCHING_CLASS)
    } else {
        classes.remove_1(SEARCHING_CLASS)
    };
}

#[island]
pub fn SearchBar(
    initial_query: Option<String>,
    kept_params: Vec<(String, String)>,
    lang: Lang,
) -> impl IntoView {
    let kept_fields = kept_params
        .into_iter()
        .map(|(name, value)| view! { <input type="hidden" name=name value=value /> })
        .collect_view();
    let initial = initial_query.unwrap_or_default();
    let query = RwSignal::new(initial.clone());
    let initial_value = initial;
    let input = NodeRef::<leptos::html::Input>::new();
    let pending_search = StoredValue::new(None::<TimeoutHandle>);
    let in_flight = StoredValue::new(None::<AbortController>);
    let search_error = RwSignal::new(None::<&'static str>);
    let unavailable_message = lang.pick(
        "La recherche a échoué. Vérifiez votre connexion puis réessayez.",
        "Search failed. Check your connection and try again.",
    );

    let run_search = move |text: String| {
        if let Some(handle) = pending_search.get_value() {
            handle.clear();
            pending_search.set_value(None);
        }
        if let Some(previous) = in_flight.get_value() {
            previous.abort();
        }
        let Ok(controller) = AbortController::new() else {
            return;
        };
        in_flight.set_value(Some(controller.clone()));
        mark_searching(true);
        spawn_local(async move {
            let Some(params) = fragment_query(&text) else {
                return;
            };
            let outcome =
                get_html_fragment(&format!("/fragments/books?{params}"), &controller.signal())
                    .await;
            if controller.signal().aborted() {
                return;
            }
            let swapped = match outcome {
                Ok(html) => swap_catalog_section(&html),
                Err(FragmentFailure::SessionExpired) => {
                    redirect_to_login();
                    return;
                }
                Err(FragmentFailure::Unavailable) => None,
            };
            match swapped {
                Some(()) => {
                    search_error.set(None);
                    sync_address_bar_and_links(&text);
                }
                None => {
                    mark_searching(false);
                    search_error.set(Some(unavailable_message));
                }
            }
        });
    };

    let schedule_search = move |text: String| {
        if let Some(handle) = pending_search.get_value() {
            handle.clear();
        }
        let handle = set_timeout_with_handle(move || run_search(text), DEBOUNCE).ok();
        pending_search.set_value(handle);
    };

    let clear_now = move || {
        query.set(String::new());
        run_search(String::new());
    };

    let on_input = move |event| {
        let text = event_target_value(&event);
        query.set(text.clone());
        schedule_search(text);
    };

    let on_keydown = move |event: leptos::ev::KeyboardEvent| {
        if event.key() != "Escape" {
            return;
        }
        event.prevent_default();
        if query.with_untracked(|text| text.is_empty()) {
            if let Some(input) = input.get_untracked() {
                let _ = input.blur();
            }
        } else {
            clear_now();
        }
    };

    let on_clear = move |_| {
        clear_now();
        if let Some(input) = input.get_untracked() {
            let _ = input.focus();
        }
    };

    let placeholder = lang.pick("Titre ou auteur", "Title or author");
    let search_aria = lang.pick(
        "Rechercher des ebooks par titre ou auteur",
        "Search ebooks by title or author",
    );
    let clear_aria = lang.pick("Effacer la recherche", "Clear search");
    let submit_aria = lang.pick("Lancer la recherche", "Submit search");

    view! {
        <div class="search-island">
            <form method="GET" action="/" class="search-form" role="search">
                <span class="search-icon"><Icon name=IconName::Search /></span>
                <input
                    type="search"
                    name="q"
                    id="search-input"
                    class="search-input"
                    placeholder=placeholder
                    aria-label=search_aria
                    autocomplete="off"
                    enterkeyhint="search"
                    node_ref=input
                    value=initial_value
                    prop:value=move || query.get()
                    on:input=on_input
                    on:keydown=on_keydown
                />
                <button
                    type="button"
                    id="search-clear-btn"
                    class="btn-search-clear"
                    hidden=move || query.with(|text| text.is_empty())
                    aria-label=clear_aria
                    title=clear_aria
                    on:click=on_clear
                >
                    <Icon name=IconName::Close />
                </button>
                {kept_fields}
                <button type="submit" class="btn-search" aria-label=submit_aria title=submit_aria>
                    <kbd class="kbd-hint">"↵"</kbd>
                </button>
            </form>
            {move || search_error.get().map(|message| view! {
                <p class="alert alert-error search-error" role="alert">{message}</p>
            })}
        </div>
    }
}
