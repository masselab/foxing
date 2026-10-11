use crate::book_card::{BookCardData, BookCardIsland, BookCardIslandProps};
use crate::lang::Lang;
use leptos::reactive::owner::Owner;
use leptos::tachys::view::{Position, RenderHtml};
use serde::Deserialize;
use std::any::Any;
use std::cell::RefCell;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsCast;

const ISLAND_TAG: &str = "LEPTOS-ISLAND";
const BOOK_CARD_COMPONENT_PREFIX: &str = "BookCardIsland_";

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = globalThis, js_name = hydrateIslandsIn)]
    fn hydrate_islands_in(root: &web_sys::Element);
}

#[derive(Deserialize)]
struct BookCardProps {
    book: BookCardData,
    lang: Lang,
}

struct CardGeneration {
    owner: Owner,
    views: Vec<Box<dyn Any>>,
}

impl Drop for CardGeneration {
    fn drop(&mut self) {
        self.views.clear();
        self.owner.cleanup();
    }
}

thread_local! {
    static LIVE_CARDS: RefCell<Option<CardGeneration>> = const { RefCell::new(None) };
}

fn is_book_card(island: &web_sys::Element) -> bool {
    island
        .get_attribute("data-component")
        .is_some_and(|name| name.starts_with(BOOK_CARD_COMPONENT_PREFIX))
}

fn hydrate_book_card(island: &web_sys::Element) -> Option<Box<dyn Any>> {
    let props = island.get_attribute("data-props")?;
    let BookCardProps { book, lang } = serde_json::from_str(&props).ok()?;
    let element = island.clone().dyn_into::<web_sys::HtmlElement>().ok()?;
    let view = BookCardIsland(BookCardIslandProps::builder().book(book).lang(lang).build());
    Some(Box::new(view.hydrate_from_position::<true>(&element, Position::Current)))
}

fn hydrate_tree(element: &web_sys::Element, views: &mut Vec<Box<dyn Any>>) {
    if element.tag_name() == ISLAND_TAG {
        if is_book_card(element) {
            views.extend(hydrate_book_card(element));
        } else {
            hydrate_islands_in(element);
        }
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
    LIVE_CARDS.with(|live| drop(live.borrow_mut().take()));
    let owner = Owner::new_root(None);
    let mut views = Vec::new();
    owner.with(|| hydrate_tree(root, &mut views));
    LIVE_CARDS.with(|live| *live.borrow_mut() = Some(CardGeneration { owner, views }));
}
