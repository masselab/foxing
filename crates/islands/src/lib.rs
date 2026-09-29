mod browser;
mod theme_toggle;

pub use theme_toggle::{ThemeLabels, ThemeToggle};

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    leptos::mount::hydrate_islands();
}
