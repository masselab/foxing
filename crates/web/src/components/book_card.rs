use crate::i18n::Language;
use domain::BookSummary;
use islands::{BookCardData, BookCardIsland, BookFileData};
use leptos::prelude::*;

fn card_data(book: &BookSummary) -> BookCardData {
    BookCardData {
        id: book.id.to_string(),
        title: book.title.clone(),
        author: book.author_name.clone(),
        description: book.description.clone(),
        has_cover: book.cover_path.is_some(),
        added_on: book.created_at.format("%d/%m/%Y").to_string(),
        files: book
            .file_ids
            .iter()
            .zip(book.formats.iter())
            .map(|(file_id, format)| BookFileData {
                id: file_id.to_string(),
                format: format.to_string(),
            })
            .collect(),
    }
}

#[component]
pub fn BookCard(
    book: BookSummary,
    #[prop(default = Language::Fr)] lang: Language,
) -> impl IntoView {
    view! { <BookCardIsland book=card_data(&book) lang=lang.island_lang() /> }
}
