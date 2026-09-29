mod auth_menu;
mod browser;
mod http;
mod lang;
mod rehydrate;
mod search_bar;
mod sort_select;
mod theme_toggle;

pub use auth_menu::AuthMenu;
pub use lang::Lang;
pub use search_bar::SearchBar;
pub use sort_select::{SortOption, SortSelect};
pub use theme_toggle::ThemeToggle;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    leptos::mount::hydrate_islands();
}
