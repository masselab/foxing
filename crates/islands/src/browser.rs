use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlDialogElement, HtmlElement, Storage, Window};

pub fn window() -> Option<Window> {
    web_sys::window()
}

pub fn document() -> Option<Document> {
    window()?.document()
}

pub fn document_element() -> Option<Element> {
    document()?.document_element()
}

fn local_storage() -> Option<Storage> {
    window()?.local_storage().ok().flatten()
}

pub fn stored_value(key: &str) -> Option<String> {
    local_storage()?.get_item(key).ok().flatten()
}

pub fn store_value(key: &str, value: &str) {
    if let Some(storage) = local_storage() {
        let _ = storage.set_item(key, value);
    }
}

pub fn forget_value(key: &str) {
    if let Some(storage) = local_storage() {
        let _ = storage.remove_item(key);
    }
}

pub fn alert(message: &str) {
    if let Some(window) = window() {
        let _ = window.alert_with_message(message);
    }
}

pub fn confirm(message: &str) -> bool {
    window()
        .and_then(|window| window.confirm_with_message(message).ok())
        .unwrap_or(false)
}

pub fn open_modal(dialog: &HtmlDialogElement) {
    if !dialog.open() {
        let _ = dialog.show_modal();
    }
}

pub fn current_path_and_query() -> Option<String> {
    let location = window()?.location();
    Some(format!(
        "{}{}",
        location.pathname().ok()?,
        location.search().ok()?
    ))
}

pub fn reload_current_page() {
    let (Some(window), Some(target)) = (window(), current_path_and_query()) else {
        return;
    };
    let _ = window.location().assign(&target);
}

pub fn origin() -> Option<String> {
    window()?.location().origin().ok()
}

pub fn field_value(id: &str) -> String {
    document()
        .and_then(|document| document.get_element_by_id(id))
        .and_then(|element| {
            js_sys::Reflect::get(&element, &wasm_bindgen::JsValue::from_str("value")).ok()
        })
        .and_then(|value| value.as_string())
        .unwrap_or_default()
}

pub fn focus_element(id: &str) {
    let target = document()
        .and_then(|document| document.get_element_by_id(id))
        .and_then(|element| element.dyn_into::<HtmlElement>().ok());
    if let Some(target) = target {
        let _ = target.focus();
    }
}
