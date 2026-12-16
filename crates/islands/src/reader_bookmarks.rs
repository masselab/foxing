use crate::lang::Lang;
use crate::pagination::page_at_progress;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReadingPlace {
    pub chapter: usize,
    pub progress: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BookmarkItem {
    pub id: String,
    pub chapter: usize,
    #[serde(rename = "chapter_progress")]
    pub progress: f64,
    pub label: String,
}

impl BookmarkItem {
    pub fn place(&self) -> ReadingPlace {
        ReadingPlace {
            chapter: self.chapter,
            progress: self.progress,
        }
    }

    pub fn shows_on(&self, chapter: usize, view: usize, views: usize) -> bool {
        self.chapter == chapter && page_at_progress(self.progress, views) == view
    }
}

pub fn book_percent(place: ReadingPlace, chapters: usize) -> u32 {
    if chapters == 0 {
        return 0;
    }
    let share = (place.chapter as f64 + place.progress.clamp(0.0, 1.0)) / chapters as f64;
    (share.clamp(0.0, 1.0) * 100.0).round() as u32
}

pub fn sorted_in_book(items: &mut [BookmarkItem]) {
    items.sort_by(|left, right| {
        left.chapter
            .cmp(&right.chapter)
            .then(left.progress.total_cmp(&right.progress))
    });
}

pub fn default_label(section: Option<&str>, chapter: usize, lang: Lang) -> String {
    match section.map(str::trim).filter(|title| !title.is_empty()) {
        Some(title) => title.to_string(),
        None => format!("{} {}", lang.pick("Chapitre", "Chapter"), chapter + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(chapter: usize, progress: f64) -> BookmarkItem {
        BookmarkItem {
            id: format!("{chapter}-{progress}"),
            chapter,
            progress,
            label: "label".to_string(),
        }
    }

    #[test]
    fn a_bookmark_shows_on_the_page_that_holds_its_place() {
        let bookmark = mark(2, 0.5);
        assert!(bookmark.shows_on(2, 5, 11));
        assert!(!bookmark.shows_on(2, 4, 11));
        assert!(!bookmark.shows_on(1, 5, 11));
        assert!(mark(0, 0.0).shows_on(0, 0, 1));
    }

    #[test]
    fn the_book_percentage_counts_whole_chapters_and_the_share_of_the_open_one() {
        let place = |chapter, progress| ReadingPlace { chapter, progress };
        assert_eq!(book_percent(place(0, 0.0), 4), 0);
        assert_eq!(book_percent(place(1, 0.5), 4), 38);
        assert_eq!(book_percent(place(3, 1.0), 4), 100);
        assert_eq!(book_percent(place(0, 0.5), 0), 0);
    }

    #[test]
    fn bookmarks_follow_the_reading_order() {
        let mut items = vec![mark(3, 0.1), mark(1, 0.9), mark(1, 0.2)];
        sorted_in_book(&mut items);
        let order: Vec<(usize, f64)> = items
            .iter()
            .map(|item| (item.chapter, item.progress))
            .collect();
        assert_eq!(order, vec![(1, 0.2), (1, 0.9), (3, 0.1)]);
    }

    #[test]
    fn a_bookmark_is_named_after_its_section_or_its_chapter() {
        assert_eq!(default_label(Some(" Le pont "), 1, Lang::Fr), "Le pont");
        assert_eq!(default_label(Some(""), 1, Lang::Fr), "Chapitre 2");
        assert_eq!(default_label(None, 0, Lang::En), "Chapter 1");
    }
}
