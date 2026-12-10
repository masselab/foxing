use crate::book_card::{BookCardIsland, BookCardIslandProps, BookCardIslandPropsSerialized};
use crate::upload::{AddBookButton, AddBookButtonProps, AddBookButtonPropsSerialized};
use leptos::reactive::owner::Owner;
use leptos::tachys::view::{Position, RenderHtml};
use std::any::Any;
use std::cell::RefCell;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

pub const CATALOG_SECTION_ID: &str = "catalog-section";
const ISLAND_TAG: &str = "LEPTOS-ISLAND";

type HydratedIsland = Box<dyn Any>;
type IslandHydrator = fn(&HtmlElement, &str) -> Option<HydratedIsland>;

const SWAPPABLE_ISLANDS: [(&str, IslandHydrator); 2] = [
    ("BookCardIsland", hydrate_book_card),
    ("AddBookButton", hydrate_add_book_button),
];

struct IslandGeneration {
    owner: Owner,
    views: Vec<HydratedIsland>,
}

impl Drop for IslandGeneration {
    fn drop(&mut self) {
        self.views.clear();
        self.owner.cleanup();
    }
}

thread_local! {
    static LIVE_GENERATION: RefCell<Option<IslandGeneration>> = const { RefCell::new(None) };
}

fn hydrate_view<V>(view: V, element: &HtmlElement) -> HydratedIsland
where
    V: RenderHtml,
    V::State: 'static,
{
    Box::new(view.hydrate_from_position::<true>(element, Position::Current))
}

fn hydrate_book_card(element: &HtmlElement, props: &str) -> Option<HydratedIsland> {
    let BookCardIslandPropsSerialized { book, lang } = serde_json::from_str(props).ok()?;
    let props = BookCardIslandProps::builder().book(book).lang(lang).build();
    Some(hydrate_view(BookCardIsland(props), element))
}

fn hydrate_add_book_button(element: &HtmlElement, props: &str) -> Option<HydratedIsland> {
    let AddBookButtonPropsSerialized { lang, class, hint } = serde_json::from_str(props).ok()?;
    let props = AddBookButtonProps::builder()
        .lang(lang)
        .class(class)
        .hint(hint)
        .build();
    Some(hydrate_view(AddBookButton(props), element))
}

fn hydrator_for(component: &str) -> Option<IslandHydrator> {
    let (name, _) = component.split_once('_')?;
    SWAPPABLE_ISLANDS
        .iter()
        .find(|(swappable, _)| *swappable == name)
        .map(|(_, hydrator)| *hydrator)
}

pub fn is_swappable_island(component: &str) -> bool {
    hydrator_for(component).is_some()
}

fn hydrate_island(island: &web_sys::Element) -> Option<HydratedIsland> {
    let component = island.get_attribute("data-component")?;
    let Some(hydrator) = hydrator_for(&component) else {
        leptos::logging::error!(
            "island {component} cannot be released after a catalog swap, so it was not hydrated"
        );
        return None;
    };
    let props = island.get_attribute("data-props")?;
    let element = island.clone().dyn_into::<HtmlElement>().ok()?;
    let hydrated = hydrator(&element, &props);
    if hydrated.is_none() {
        leptos::logging::error!("island {component} has props that do not match its component");
    }
    hydrated
}

fn hydrate_tree(element: &web_sys::Element, views: &mut Vec<HydratedIsland>) {
    if element.tag_name() == ISLAND_TAG {
        views.extend(hydrate_island(element));
        return;
    }
    let children = element.children();
    for index in 0..children.length() {
        if let Some(child) = children.item(index) {
            hydrate_tree(&child, views);
        }
    }
}

pub fn replace_swapped_islands(root: &web_sys::Element) {
    LIVE_GENERATION.with(|live| drop(live.borrow_mut().take()));
    let owner = Owner::new_root(None);
    let mut views = Vec::new();
    owner.with(|| hydrate_tree(root, &mut views));
    LIVE_GENERATION.with(|live| *live.borrow_mut() = Some(IslandGeneration { owner, views }));
}

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate_catalog_section() {
    let section = crate::browser::document()
        .and_then(|document| document.get_element_by_id(CATALOG_SECTION_ID));
    if let Some(section) = section {
        replace_swapped_islands(&section);
    }
}
