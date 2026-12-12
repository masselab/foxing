use axum::body::Body;
use axum::http::{header, Request};
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::AssertSqlSafe;
use std::io::Write;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

pub struct CalibreBook<'a> {
    pub title: &'a str,
    pub authors: &'a [&'a str],
    pub epub: Vec<u8>,
}

fn sql_text(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

async fn metadata_db(books: &[CalibreBook<'_>]) -> Vec<u8> {
    let staging = tempfile::tempdir().unwrap();
    let path = staging.path().join("metadata.db");
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect(&format!("sqlite://{}?mode=rwc", path.display()))
        .await
        .unwrap();
    let mut statements = vec![
        "CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT NOT NULL, path TEXT NOT NULL, has_cover BOOL DEFAULT 0, series_index REAL NOT NULL DEFAULT 1.0, sort TEXT, pubdate TIMESTAMP DEFAULT '0101-01-01 00:00:00+00:00', uuid TEXT, timestamp TIMESTAMP)".to_string(),
        "CREATE TABLE publishers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)".to_string(),
        "CREATE TABLE books_publishers_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, publisher INTEGER NOT NULL)".to_string(),
        "CREATE TABLE languages (id INTEGER PRIMARY KEY, lang_code TEXT NOT NULL)".to_string(),
        "CREATE TABLE books_languages_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, lang_code INTEGER NOT NULL, item_order INTEGER NOT NULL DEFAULT 0)".to_string(),
        "CREATE TABLE identifiers (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, type TEXT NOT NULL DEFAULT 'isbn', val TEXT NOT NULL)".to_string(),
        "CREATE TABLE series (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)".to_string(),
        "CREATE TABLE books_series_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, series INTEGER NOT NULL)".to_string(),
        "CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL)".to_string(),
        "CREATE TABLE books_tags_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, tag INTEGER NOT NULL)".to_string(),
        "CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sort TEXT)".to_string(),
        "CREATE TABLE books_authors_link (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, author INTEGER NOT NULL)".to_string(),
        "CREATE TABLE comments (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, text TEXT NOT NULL)".to_string(),
        "CREATE TABLE data (id INTEGER PRIMARY KEY, book INTEGER NOT NULL, format TEXT NOT NULL, uncompressed_size INTEGER NOT NULL, name TEXT NOT NULL)".to_string(),
    ];
    let mut author_ids: Vec<&str> = Vec::new();
    for (index, book) in books.iter().enumerate() {
        let book_id = index + 1;
        statements.push(format!(
            "INSERT INTO books (id, title, path) VALUES ({book_id}, {}, {})",
            sql_text(book.title),
            sql_text(&book_folder(book, book_id))
        ));
        statements.push(format!(
            "INSERT INTO data (book, format, uncompressed_size, name) VALUES ({book_id}, 'EPUB', 1, {})",
            sql_text(book.title)
        ));
        for author in book.authors {
            let author_id = match author_ids.iter().position(|known| known == author) {
                Some(position) => position + 1,
                None => {
                    author_ids.push(author);
                    statements.push(format!(
                        "INSERT INTO authors (id, name) VALUES ({}, {})",
                        author_ids.len(),
                        sql_text(author)
                    ));
                    author_ids.len()
                }
            };
            statements.push(format!(
                "INSERT INTO books_authors_link (book, author) VALUES ({book_id}, {author_id})"
            ));
        }
    }
    for statement in statements {
        sqlx::query(AssertSqlSafe(statement))
            .execute(&pool)
            .await
            .unwrap();
    }
    pool.close().await;
    std::fs::read(path).unwrap()
}

fn book_folder(book: &CalibreBook<'_>, book_id: usize) -> String {
    format!("Library Author/{} ({book_id})", book.title)
}

pub async fn calibre_library_zip(books: &[CalibreBook<'_>]) -> Vec<u8> {
    let metadata = metadata_db(books).await;
    let mut buffer = Vec::new();
    let mut zip = ZipWriter::new(std::io::Cursor::new(&mut buffer));
    zip.start_file("metadata.db", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&metadata).unwrap();
    for (index, book) in books.iter().enumerate() {
        zip.start_file(
            format!("{}/{}.epub", book_folder(book, index + 1), book.title),
            SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(&book.epub).unwrap();
    }
    zip.finish().unwrap();
    buffer
}

pub fn calibre_upload_request(library_zip: &[u8]) -> Request<Body> {
    let boundary = "calibre-library-boundary";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"library.zip\"\r\nContent-Type: application/zip\r\n\r\n").into_bytes();
    body.extend_from_slice(library_zip);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Request::builder()
        .uri("/api/import/calibre/upload")
        .method("POST")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::ACCEPT, "application/json")
        .body(Body::from(body))
        .unwrap()
}
