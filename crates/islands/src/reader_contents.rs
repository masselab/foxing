use crate::browser::{document, open_modal};
use crate::icon::{Icon, IconName};
use crate::lang::Lang;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TocItem {
    pub title: String,
    pub depth: u8,
    pub position: usize,
    pub anchor: Option<String>,
}

pub fn current_item(items: &[TocItem], position: usize) -> Option<usize> {
    items
        .iter()
        .position(|item| item.position == position)
        .or_else(|| items.iter().rposition(|item| item.position < position))
}

#[component]
pub fn ContentsDrawer(
    items: Vec<TocItem>,
    lang: Lang,
    #[prop(into)] current: Signal<Option<usize>>,
    #[prop(into)] on_open: Callback<()>,
    #[prop(into)] on_pick: Callback<usize>,
    #[prop(optional, into)] paper_class: Option<Signal<String>>,
    #[prop(optional)] open_requests: Option<RwSignal<u64>>,
) -> impl IntoView {
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let heading = lang.pick("Sommaire", "Contents");
    let close_label = lang.pick("Fermer le sommaire", "Close contents");

    let close = move || {
        if let Some(dialog) = dialog.get_untracked() {
            dialog.close();
        }
    };
    let open = move || {
        on_open.run(());
        let Some(dialog) = dialog.get_untracked() else {
            return;
        };
        open_modal(&dialog);
        let current_entry = document()
            .and_then(|page| {
                page.query_selector(".reader-toc-entry[aria-current]")
                    .ok()
                    .flatten()
            })
            .and_then(|entry| entry.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(entry) = current_entry {
            let _ = entry.focus();
        }
    };
    if let Some(requests) = open_requests {
        Effect::new(move |seen: Option<u64>| {
            let requested = requests.get();
            if seen.is_some_and(|seen| seen != requested) {
                open();
            }
            requested
        });
    }
    let header_class = if open_requests.is_some() {
        "btn btn-ghost reader-toc-header-trigger"
    } else {
        "btn btn-ghost"
    };
    let backdrop_close = move |event: leptos::ev::MouseEvent| {
        if event.target() == event.current_target() {
            close();
        }
    };
    let dialog_class = move || {
        let paper = paper_class.map(|class| class.get()).unwrap_or_default();
        format!("reader-toc-dialog {paper}")
    };

    let entries = items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let class = format!("reader-toc-entry toc-depth-{}", item.depth);
            let is_current = move || current.get() == Some(index);
            view! {
                <li>
                    <button
                        type="button"
                        class=class
                        aria-current=move || is_current().then_some("true")
                        on:click=move |_| {
                            close();
                            on_pick.run(index);
                        }
                    >
                        {item.title}
                    </button>
                </li>
            }
        })
        .collect_view();

    view! {
        <button
            type="button"
            id="contents-btn"
            class=header_class
            aria-label=heading
            title=heading
            aria-haspopup="dialog"
            on:click=move |_| open()
        >
            <Icon name=IconName::Contents />
        </button>
        <dialog
            class=dialog_class
            aria-labelledby="reader-toc-title"
            node_ref=dialog
            on:click=backdrop_close
        >
            <div class="reader-toc-panel">
                <div class="modal-header reader-toc-header">
                    <h2 id="reader-toc-title" class="modal-title">{heading}</h2>
                    <button type="button" class="btn-modal-close" aria-label=close_label on:click=move |_| close()>
                        <Icon name=IconName::Close />
                    </button>
                </div>
                <nav aria-labelledby="reader-toc-title">
                    <ol class="reader-toc-list">{entries}</ol>
                </nav>
            </div>
        </dialog>
    }
}

fn top_visible_page(scroller: &web_sys::Element) -> usize {
    let top = scroller.scroll_top();
    let pages = scroller.get_elements_by_class_name("pdf-page");
    (0..pages.length())
        .filter_map(|index| pages.item(index))
        .filter_map(|page| page.dyn_into::<web_sys::HtmlElement>().ok())
        .take_while(|page| page.offset_top() <= top + page.offset_height() / 3)
        .count()
        .saturating_sub(1)
}

#[island]
pub fn PdfOutline(items: Vec<TocItem>, lang: Lang) -> impl IntoView {
    let positions: Vec<usize> = items.iter().map(|item| item.position).collect();
    let lookup = StoredValue::new(items.clone());
    let current = RwSignal::new(None::<usize>);
    let scroller =
        move || document().and_then(|page| page.query_selector(".pdf-scroller").ok().flatten());
    let on_open = move |_| {
        if let Some(scroller) = scroller() {
            let page = top_visible_page(&scroller);
            current.set(lookup.with_value(|items| current_item(items, page)));
        }
    };
    let on_pick = move |index: usize| {
        let target = positions
            .get(index)
            .and_then(|page| document()?.get_element_by_id(&format!("pdf-page-{}", page + 1)));
        if let Some(target) = target {
            target.scroll_into_view();
        }
    };
    view! {
        <ContentsDrawer items=items lang=lang current=current on_open=on_open on_pick=on_pick />
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(position: usize) -> TocItem {
        TocItem {
            title: format!("entry {position}"),
            depth: 0,
            position,
            anchor: None,
        }
    }

    #[test]
    fn the_first_entry_of_the_open_chapter_is_current() {
        let items = [item(0), item(2), item(2), item(5)];
        assert_eq!(current_item(&items, 2), Some(1));
    }

    #[test]
    fn a_chapter_without_its_own_entry_belongs_to_the_previous_one() {
        let items = [item(1), item(3)];
        assert_eq!(current_item(&items, 4), Some(1));
        assert_eq!(current_item(&items, 0), None);
    }
}
