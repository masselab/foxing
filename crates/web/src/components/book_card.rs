use crate::i18n::Language;
use domain::{credited, secondary_contributors, BookSummary};
use islands::{
    BookCardData, BookCardIsland, BookFileData, CreditData, LanguageData, PublicationData,
    SeriesData,
};
use leptos::prelude::*;

fn card_data(book: &BookSummary, can_delete: bool, lang: Language) -> BookCardData {
    BookCardData {
        id: book.id.to_string(),
        title: book.title.clone(),
        author: book.byline(),
        author_names: credited(&book.contributors)
            .map(|contributor| contributor.author.name.clone())
            .collect(),
        credits: secondary_contributors(&book.contributors)
            .into_iter()
            .map(|contributor| CreditData {
                role: contributor.role.code().to_string(),
                name: contributor.author.name.clone(),
            })
            .collect(),
        series: book.series.as_ref().map(|entry| SeriesData {
            name: entry.series.name.clone(),
            index: entry.index.value(),
        }),
        tags: book.tags.iter().map(|tag| tag.name.clone()).collect(),
        publication: PublicationData {
            publisher: book.publication.publisher.clone(),
            published: book
                .publication
                .published
                .as_ref()
                .map(|date| date.as_str().to_string()),
            languages: book
                .publication
                .languages
                .iter()
                .map(|language| LanguageData {
                    code: language.tag().to_string(),
                    name: language.name().to_string(),
                })
                .collect(),
            isbn: book.publication.isbn().map(str::to_string),
        },
        description: book.description.clone(),
        has_cover: book.cover_path.is_some(),
        added_on: lang.date(book.created_at),
        files: book
            .file_ids
            .iter()
            .zip(book.formats.iter())
            .map(|(file_id, format)| BookFileData {
                id: file_id.to_string(),
                format: format.to_string(),
            })
            .collect(),
        can_delete,
    }
}

#[component]
pub fn BookCard(
    book: BookSummary,
    #[prop(default = Language::default())] lang: Language,
    #[prop(default = false)] can_delete: bool,
) -> impl IntoView {
    view! { <BookCardIsland book=card_data(&book, can_delete, lang) lang=lang.island_lang() /> }
}
