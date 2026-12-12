use std::cmp::Ordering;
use std::collections::HashSet;

use domain::{
    author_sort_name, BookFormat, BookPage, BookRepository, BookSortOrder, DomainError, PageAnchor,
    PageRequest,
};
use infrastructure::sqlite::{init_sqlite_pool, SqliteBookRepository};
use sqlx::SqlitePool;
use uuid::Uuid;

const PER_PAGE: u32 = 4;
const SORTS: [BookSortOrder; 4] = [
    BookSortOrder::Recent,
    BookSortOrder::TitleAsc,
    BookSortOrder::TitleDesc,
    BookSortOrder::AuthorAsc,
];

#[derive(Clone)]
struct SeededBook {
    id: Uuid,
    title: String,
    author_name: String,
    author_sort: String,
    created_at: String,
    formats: Vec<BookFormat>,
}

struct Library {
    _dir: tempfile::TempDir,
    pool: SqlitePool,
    books: Vec<SeededBook>,
}

struct Filter {
    query: Option<&'static str>,
    format: Option<BookFormat>,
}

const FILTERS: [Filter; 4] = [
    Filter {
        query: None,
        format: None,
    },
    Filter {
        query: None,
        format: Some(BookFormat::Epub),
    },
    Filter {
        query: Some("a"),
        format: None,
    },
    Filter {
        query: Some("writer"),
        format: Some(BookFormat::Pdf),
    },
];

impl Filter {
    fn keeps(&self, book: &SeededBook) -> bool {
        let matches_query = self.query.is_none_or(|query| {
            book.title.to_lowercase().contains(query)
                || book.author_name.to_lowercase().contains(query)
        });
        let matches_format = self
            .format
            .is_none_or(|format| book.formats.contains(&format));
        matches_query && matches_format
    }
}

async fn insert_author(pool: &SqlitePool, name: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO authors (id, name, sort_name) VALUES (?, ?, ?)")
        .bind(id.to_string())
        .bind(name)
        .bind(author_sort_name(name))
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn seeded_library() -> Library {
    let dir = tempfile::tempdir().unwrap();
    let pool = init_sqlite_pool(&format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("paging.db").display()
    ))
    .await
    .unwrap();
    let mut authors = Vec::new();
    for name in [
        "Ada Writer",
        "ada writer",
        "ADA WRITER",
        "Zed Tie",
        "Mona Lisa",
    ] {
        authors.push((insert_author(&pool, name).await, name.to_string()));
    }
    let titles = [
        "Same Title",
        "Same Title",
        "Same Title",
        "same title",
        "SAME TITLE",
        "Alpha",
        "alpha",
        "ALPHA",
        "Tie Breaker",
        "Tie Breaker",
        "Beta",
        "Gamma",
        "delta",
        "Epsilon",
        "zeta",
        "Eta",
        "Theta",
        "iota",
        "Kappa",
        "Lambda",
        "Mu",
        "Nu",
        "Xi",
        "Omicron",
        "Pi",
        "Rho",
        "Sigma",
        "Tau",
        "Upsilon",
        "Phi",
        "Chi",
        "Psi",
        "Omega",
    ];
    let mut books = Vec::new();
    for (index, title) in titles.iter().enumerate() {
        let (author_id, author_name) = authors[index % authors.len()].clone();
        let created_at = format!("2026-01-0{}T00:00:00+00:00", 1 + index % 3);
        let formats = match index % 3 {
            0 => vec![BookFormat::Epub],
            1 => vec![BookFormat::Pdf],
            _ => vec![BookFormat::Epub, BookFormat::Pdf],
        };
        let id = Uuid::new_v4();
        let author_sort = author_sort_name(&author_name);
        sqlx::query("INSERT INTO books (id, title, author_sort, created_at) VALUES (?, ?, ?, ?)")
            .bind(id.to_string())
            .bind(*title)
            .bind(&author_sort)
            .bind(&created_at)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO book_contributors (book_id, author_id, role, position) VALUES (?, ?, 'aut', 0)",
        )
        .bind(id.to_string())
        .bind(author_id.to_string())
        .execute(&pool)
        .await
        .unwrap();
        for format in &formats {
            sqlx::query("INSERT INTO book_files (id, book_id, format, file_path, size_bytes) VALUES (?, ?, ?, ?, 1)")
                .bind(Uuid::new_v4().to_string())
                .bind(id.to_string())
                .bind(format.extension())
                .bind(format!("books/{index}.{}", format.extension()))
                .execute(&pool)
                .await
                .unwrap();
        }
        books.push(SeededBook {
            id,
            title: title.to_string(),
            author_name,
            author_sort,
            created_at,
            formats,
        });
    }
    Library {
        _dir: dir,
        pool,
        books,
    }
}

fn nocase(value: &str) -> String {
    value.to_ascii_lowercase()
}

fn expected_order(books: &[SeededBook], filter: &Filter, sort: BookSortOrder) -> Vec<Uuid> {
    let mut kept: Vec<&SeededBook> = books.iter().filter(|book| filter.keeps(book)).collect();
    let id_text = |book: &SeededBook| book.id.to_string();
    kept.sort_by(|left, right| -> Ordering {
        match sort {
            BookSortOrder::Recent => {
                (&right.created_at, id_text(right)).cmp(&(&left.created_at, id_text(left)))
            }
            BookSortOrder::TitleAsc => {
                (nocase(&left.title), id_text(left)).cmp(&(nocase(&right.title), id_text(right)))
            }
            BookSortOrder::TitleDesc => {
                (nocase(&right.title), id_text(right)).cmp(&(nocase(&left.title), id_text(left)))
            }
            BookSortOrder::AuthorAsc => (nocase(&left.author_sort), id_text(left))
                .cmp(&(nocase(&right.author_sort), id_text(right))),
        }
    });
    kept.into_iter().map(|book| book.id).collect()
}

async fn fetch(
    repo: &SqliteBookRepository,
    filter: &Filter,
    sort: BookSortOrder,
    request: PageRequest,
) -> Result<BookPage, DomainError> {
    repo.search_page(filter.query, filter.format, sort, request)
        .await
}

fn ids(page: &BookPage) -> Vec<Uuid> {
    page.items.iter().map(|book| book.id).collect()
}

fn assert_walk(walked: &[Uuid], expected: &[Uuid], context: &str) {
    let distinct: HashSet<&Uuid> = walked.iter().collect();
    assert_eq!(
        distinct.len(),
        walked.len(),
        "duplicate entries while {context}"
    );
    assert_eq!(
        walked, expected,
        "missing or misplaced entries while {context}"
    );
}

#[tokio::test]
async fn walking_numbered_pages_lists_every_book_once_under_every_sort_and_filter() {
    let library = seeded_library().await;
    let repo = SqliteBookRepository::new(library.pool.clone());
    for sort in SORTS {
        for filter in &FILTERS {
            let expected = expected_order(&library.books, filter, sort);
            assert!(
                expected.len() > 2 * PER_PAGE as usize,
                "the filter must span several pages"
            );
            let first = fetch(&repo, filter, sort, PageRequest::new(1, PER_PAGE).unwrap())
                .await
                .unwrap();
            assert_eq!(first.total, expected.len() as u64);
            let mut walked = Vec::new();
            for number in 1..=first.page_count() {
                let page = fetch(
                    &repo,
                    filter,
                    sort,
                    PageRequest::new(number, PER_PAGE).unwrap(),
                )
                .await
                .unwrap();
                walked.extend(ids(&page));
            }
            assert_walk(
                &walked,
                &expected,
                &format!(
                    "walking numbered pages by {sort:?} with {:?}/{:?}",
                    filter.query, filter.format
                ),
            );
        }
    }
}

#[tokio::test]
async fn following_next_and_previous_anchors_lists_every_book_once_under_every_sort_and_filter() {
    let library = seeded_library().await;
    let repo = SqliteBookRepository::new(library.pool.clone());
    for sort in SORTS {
        for filter in &FILTERS {
            let expected = expected_order(&library.books, filter, sort);
            let context = format!("{sort:?} with {:?}/{:?}", filter.query, filter.format);

            let mut page = fetch(&repo, filter, sort, PageRequest::new(1, PER_PAGE).unwrap())
                .await
                .unwrap();
            let page_count = page.page_count();
            let mut forward = ids(&page);
            for number in 2..=page_count {
                let after = PageAnchor::After(*forward.last().unwrap());
                page = fetch(
                    &repo,
                    filter,
                    sort,
                    PageRequest::anchored(number, PER_PAGE, after).unwrap(),
                )
                .await
                .unwrap();
                assert_eq!(page.page, number);
                forward.extend(ids(&page));
            }
            assert_walk(
                &forward,
                &expected,
                &format!("following next anchors by {context}"),
            );

            let mut backward_pages = vec![ids(&fetch(
                &repo,
                filter,
                sort,
                PageRequest::new(page_count, PER_PAGE).unwrap(),
            )
            .await
            .unwrap())];
            for number in (2..page_count).rev() {
                let before = PageAnchor::Before(backward_pages.last().unwrap()[0]);
                let page = fetch(
                    &repo,
                    filter,
                    sort,
                    PageRequest::anchored(number, PER_PAGE, before).unwrap(),
                )
                .await
                .unwrap();
                assert_eq!(
                    page.items.len(),
                    PER_PAGE as usize,
                    "a previous page is always full ({context})"
                );
                backward_pages.push(ids(&page));
            }
            backward_pages.push(ids(&fetch(
                &repo,
                filter,
                sort,
                PageRequest::new(1, PER_PAGE).unwrap(),
            )
            .await
            .unwrap()));
            let backward: Vec<Uuid> = backward_pages.into_iter().rev().flatten().collect();
            assert_walk(
                &backward,
                &expected,
                &format!("following previous anchors by {context}"),
            );
        }
    }
}

#[tokio::test]
async fn an_anchor_whose_book_is_gone_is_reported_as_not_found() {
    let library = seeded_library().await;
    let repo = SqliteBookRepository::new(library.pool.clone());
    let filter = Filter {
        query: None,
        format: None,
    };
    let gone = PageRequest::anchored(2, PER_PAGE, PageAnchor::After(Uuid::new_v4())).unwrap();
    let error = fetch(&repo, &filter, BookSortOrder::TitleAsc, gone)
        .await
        .unwrap_err();
    assert!(matches!(error, DomainError::NotFound(_)), "{error:?}");

    let last = expected_order(&library.books, &filter, BookSortOrder::TitleAsc)
        .pop()
        .unwrap();
    let misplaced = PageRequest::anchored(2, PER_PAGE, PageAnchor::After(last)).unwrap();
    let error = fetch(&repo, &filter, BookSortOrder::TitleAsc, misplaced)
        .await
        .unwrap_err();
    let DomainError::MisplacedPageAnchor { page } = error else {
        panic!("{error:?}")
    };
    let past_the_end = PageRequest::anchored(page, PER_PAGE, PageAnchor::After(last)).unwrap();
    let error = fetch(&repo, &filter, BookSortOrder::TitleAsc, past_the_end)
        .await
        .unwrap_err();
    assert!(matches!(error, DomainError::NotFound(_)), "{error:?}");
}

#[tokio::test]
async fn an_anchor_on_another_page_reports_the_page_it_lies_on() {
    let library = seeded_library().await;
    let repo = SqliteBookRepository::new(library.pool.clone());
    for sort in SORTS {
        for filter in &FILTERS {
            let expected = expected_order(&library.books, filter, sort);
            let context = format!("{sort:?} with {:?}/{:?}", filter.query, filter.format);
            let per_page = PER_PAGE as usize;
            assert!(
                expected.len() > 3 * per_page,
                "{context} must span four pages"
            );
            let end_of_first = PageAnchor::After(expected[per_page - 1]);
            let start_of_third = PageAnchor::Before(expected[2 * per_page]);
            for (number, anchor) in [
                (3, end_of_first),
                (u32::MAX, end_of_first),
                (3, start_of_third),
            ] {
                let request = PageRequest::anchored(number, PER_PAGE, anchor).unwrap();
                let error = fetch(&repo, filter, sort, request).await.unwrap_err();
                assert!(
                    matches!(error, DomainError::MisplacedPageAnchor { page: 2 }),
                    "page {number} {anchor:?} by {context}: {error:?}"
                );
            }
            for (number, anchor) in [(2, end_of_first), (2, start_of_third)] {
                let request = PageRequest::anchored(number, PER_PAGE, anchor).unwrap();
                let page = fetch(&repo, filter, sort, request).await.unwrap();
                assert_eq!(
                    ids(&page),
                    expected[per_page..2 * per_page],
                    "page {number} {anchor:?} by {context}"
                );
            }
        }
    }
}

#[test]
fn the_first_page_never_carries_an_anchor() {
    assert!(PageRequest::anchored(1, PER_PAGE, PageAnchor::After(Uuid::new_v4())).is_err());
    assert!(PageRequest::anchored(1, PER_PAGE, PageAnchor::Before(Uuid::new_v4())).is_err());
    assert!(PageRequest::anchored(0, PER_PAGE, PageAnchor::After(Uuid::new_v4())).is_err());
    assert!(PageRequest::anchored(2, 0, PageAnchor::After(Uuid::new_v4())).is_err());
}
