mod auth_menu;
mod book_card;
mod browser;
mod bus;
mod confirm_button;
mod delivery_toasts;
mod device_picker;
mod epub_reader;
mod file_picker;
mod hardcover_link;
mod http;
mod icon;
mod lang;
mod online_lookup;
mod opds;
mod pagination;
mod problem;
mod reader_bookmarks;
mod reader_contents;
mod reader_input;
mod reading_status;
mod rehydrate;
mod search_bar;
mod smtp_test;
mod sort_select;
mod theme_toggle;
mod upload;

pub use auth_menu::{AuthMenu, SignedInUser};
pub use book_card::{
    filter_url, BookCardData, BookCardIsland, BookFileData, CreditData, LanguageData,
    PublicationData, SeriesData,
};
pub use confirm_button::DeleteButton;
pub use delivery_toasts::DeliveryToasts;
pub use device_picker::DevicePicker;
pub use epub_reader::EpubReader;
pub use file_picker::FilePicker;
pub use hardcover_link::HardcoverLinkWatcher;
pub use icon::{Icon, IconName};
pub use lang::Lang;
pub use opds::{KindleAddress, OpdsFeedUrl};
pub use problem::{author_or_none, refusal_for_status, InputField, InputProblem, InvalidInput};
pub use reader_bookmarks::{BookmarkItem, ReadingPlace};
pub use reader_contents::{PdfOutline, TocItem};
pub use rehydrate::is_swappable_island;
pub use search_bar::SearchBar;
pub use smtp_test::SmtpTestPanel;
pub use sort_select::{SortOption, SortSelect};
pub use theme_toggle::ThemeToggle;
pub use upload::{AddBookButton, UploadDropzone};

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    leptos::mount::hydrate_islands();
}
