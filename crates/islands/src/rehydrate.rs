use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = globalThis, js_name = hydrateIslandsIn)]
    fn hydrate_islands_in(root: &web_sys::Element);
}

pub fn hydrate_new_islands(root: &web_sys::Element) {
    hydrate_islands_in(root);
}
