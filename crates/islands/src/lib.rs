mod auth_menu;
mod browser;
mod http;
mod lang;
mod theme_toggle;

pub use auth_menu::AuthMenu;
pub use lang::Lang;
pub use theme_toggle::ThemeToggle;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    leptos::mount::hydrate_islands();
}
