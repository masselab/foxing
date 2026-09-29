use web_sys::{Element, Storage};

pub fn stored_value(key: &str) -> Option<String> {
    local_storage()?.get_item(key).ok().flatten()
}

pub fn store_value(key: &str, value: &str) {
    if let Some(storage) = local_storage() {
        let _ = storage.set_item(key, value);
    }
}

pub fn document_element() -> Option<Element> {
    web_sys::window()?.document()?.document_element()
}

fn local_storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
