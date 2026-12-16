use domain::{Bookmark, ChapterLocator};
use uuid::Uuid;

#[test]
fn a_chapter_place_converts_to_and_from_a_share_of_the_book() {
    let place = ChapterLocator::new(1, 0.5).unwrap();
    assert_eq!(place.book_percentage(4), 0.375);
    assert_eq!(ChapterLocator::at_percentage(0.375, 4), Some(place));
    assert_eq!(
        ChapterLocator::at_percentage(1.0, 4),
        Some(ChapterLocator::new(3, 1.0).unwrap())
    );
    assert_eq!(ChapterLocator::at_percentage(0.5, 0), None);
    assert_eq!(ChapterLocator::at_percentage(f64::NAN, 3), None);
}

#[test]
fn a_place_must_lie_inside_the_book() {
    assert!(ChapterLocator::new(0, 1.01).is_err());
    assert!(ChapterLocator::new(0, f64::NAN).is_err());
    let place = ChapterLocator::new(3, 0.0).unwrap();
    assert!(place.within(4).is_ok());
    assert!(place.within(3).is_err());
}

#[test]
fn a_bookmark_label_is_tidied_and_cannot_be_blank() {
    let place = ChapterLocator::new(0, 0.0).unwrap();
    let bookmark =
        Bookmark::new(Uuid::new_v4(), Uuid::new_v4(), place, " Le\u{7}  pont\n").unwrap();
    assert_eq!(bookmark.label, "Le pont");
    assert!(Bookmark::new(Uuid::new_v4(), Uuid::new_v4(), place, " \n ").is_err());
    let long = "x".repeat(500);
    let bookmark = Bookmark::new(Uuid::new_v4(), Uuid::new_v4(), place, &long).unwrap();
    assert!(bookmark.label.chars().count() <= 201);
}
