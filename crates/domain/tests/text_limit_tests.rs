use domain::{Author, Book, DomainError};
use uuid::Uuid;

fn is_validation_error<T: std::fmt::Debug>(
    outcome: Result<T, DomainError>,
    expected: &str,
) -> bool {
    match outcome {
        Err(DomainError::InvalidInput(problem)) => problem.to_string().contains(expected),
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[test]
fn book_titles_are_limited_to_512_characters() {
    assert!(Book::new("t".repeat(512), Uuid::new_v4(), None, None).is_ok());
    assert!(Book::new("\u{e9}".repeat(512), Uuid::new_v4(), None, None).is_ok());
    assert!(Book::new(
        format!("  {}  ", "t".repeat(512)),
        Uuid::new_v4(),
        None,
        None
    )
    .is_ok());
    assert!(is_validation_error(
        Book::new("t".repeat(513), Uuid::new_v4(), None, None),
        "Book title is longer than 512 characters"
    ));
}

#[test]
fn author_bylines_are_limited_to_1024_characters() {
    assert!(Author::new("a".repeat(1024)).is_ok());
    assert!(Author::new("\u{e9}".repeat(1024)).is_ok());
    assert!(is_validation_error(
        Author::new("a".repeat(1025)),
        "Author byline is longer than 1024 characters"
    ));
}

#[test]
fn book_descriptions_are_limited_to_65536_characters_and_never_truncated() {
    let at_limit = Book::new("Title", Uuid::new_v4(), Some("d".repeat(65_536)), None).unwrap();
    assert_eq!(
        at_limit
            .description
            .map(|description| description.chars().count()),
        Some(65_536)
    );
    assert!(is_validation_error(
        Book::new("Title", Uuid::new_v4(), Some("d".repeat(65_537)), None),
        "Book description is longer than 65536 characters"
    ));
}

#[test]
fn metadata_edits_respect_the_same_limits_and_leave_the_book_unchanged() {
    let mut book = Book::new("Title", Uuid::new_v4(), Some("Kept".to_string()), None).unwrap();
    let author_id = book.author_id;

    assert!(is_validation_error(
        book.update_metadata("t".repeat(513), author_id, None),
        "Book title"
    ));
    assert!(is_validation_error(
        book.update_metadata("Title", author_id, Some("d".repeat(65_537))),
        "Book description"
    ));

    assert_eq!(book.title, "Title");
    assert_eq!(book.description.as_deref(), Some("Kept"));
}
