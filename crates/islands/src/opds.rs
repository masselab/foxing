use crate::browser::origin;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::time::Duration;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;

const FEED_PATH: &str = "/opds?format=xml";
const CATALOG_PATH: &str = "/kindle";
const TOAST_DURATION: Duration = Duration::from_secs(3);

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["navigator", "clipboard"], js_name = writeText, catch)]
    fn write_clipboard_text(text: &str) -> Result<js_sys::Promise, JsValue>;
}

async fn copy_to_clipboard(text: &str) -> bool {
    match write_clipboard_text(text) {
        Ok(promise) => JsFuture::from(promise).await.is_ok(),
        Err(_) => false,
    }
}

#[island]
pub fn OpdsFeedUrl(
    copy_label: String,
    copied_label: String,
    aria_label: String,
    raw_label: String,
    raw_hint: String,
) -> impl IntoView {
    let url = RwSignal::new(FEED_PATH.to_string());
    let copied = RwSignal::new(false);
    let field = NodeRef::<leptos::html::Input>::new();

    Effect::new(move |_| {
        if let Some(origin) = origin() {
            url.set(format!("{origin}{FEED_PATH}"));
        }
    });

    let copy = move |_| {
        let text = url.get_untracked();
        spawn_local(async move {
            if copy_to_clipboard(&text).await {
                copied.set(true);
                set_timeout(move || copied.set(false), TOAST_DURATION);
            } else if let Some(field) = field.get_untracked() {
                field.select();
            }
        });
    };

    view! {
        <div class="url-copy-row">
            <input
                type="text"
                id="opds-feed-url-input"
                class="url-input"
                readonly=true
                node_ref=field
                aria-label=aria_label
                prop:value=move || url.get()
                value=FEED_PATH
            />
            <button type="button" class="btn btn-primary" on:click=copy>
                <span aria-hidden="true">"📋 "</span>
                <span>{copy_label}</span>
            </button>
            <a href=FEED_PATH class="btn btn-secondary" title=raw_hint>
                <span aria-hidden="true">"🔗 "</span>
                <span>{raw_label}</span>
            </a>
        </div>
        <span id="copy-toast" class="copy-toast" style:display=move || if copied.get() { "inline" } else { "none" }>
            {copied_label}
        </span>
    }
}

#[island]
pub fn KindleAddress() -> impl IntoView {
    let address = RwSignal::new("http://.../kindle".to_string());
    Effect::new(move |_| {
        if let Some(origin) = origin() {
            address.set(format!("{origin}{CATALOG_PATH}"));
        }
    });

    view! { <code class="code-badge" id="kindle-addr-display">{move || address.get()}</code> }
}
