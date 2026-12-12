use super::{parse_uuid, repository_error, write_contributors};
use domain::{
    Book, Classification, DomainError, Identifier, LanguageCode, PartialDate, Publication, Series,
    SeriesEntry, SeriesIndex, SeriesPlacement, Tag,
};
use sqlx::sqlite::{SqliteConnection, SqliteRow};
use sqlx::{AssertSqlSafe, Row};
use uuid::Uuid;

pub(crate) struct BookLinks {
    author_ids: Vec<String>,
    series_ids: Vec<String>,
    tag_ids: Vec<String>,
    publisher_ids: Vec<String>,
}

const UNLINKED_DELETES: [(&str, &str); 4] = [
    (
        "authors",
        "NOT EXISTS (SELECT 1 FROM book_contributors l WHERE l.author_id = authors.id)",
    ),
    (
        "series",
        "NOT EXISTS (SELECT 1 FROM books l WHERE l.series_id = series.id)",
    ),
    (
        "tags",
        "NOT EXISTS (SELECT 1 FROM book_tags l WHERE l.tag_id = tags.id)",
    ),
    (
        "publishers",
        "NOT EXISTS (SELECT 1 FROM books l WHERE l.publisher_id = publishers.id)",
    ),
];

pub(crate) async fn book_links(
    connection: &mut SqliteConnection,
    book_id: Uuid,
) -> Result<BookLinks, DomainError> {
    let id = book_id.to_string();
    let author_ids =
        sqlx::query_scalar("SELECT author_id FROM book_contributors WHERE book_id = ?")
            .bind(&id)
            .fetch_all(&mut *connection)
            .await
            .map_err(repository_error)?;
    let series_ids =
        sqlx::query_scalar("SELECT series_id FROM books WHERE id = ? AND series_id IS NOT NULL")
            .bind(&id)
            .fetch_all(&mut *connection)
            .await
            .map_err(repository_error)?;
    let tag_ids = sqlx::query_scalar("SELECT tag_id FROM book_tags WHERE book_id = ?")
        .bind(&id)
        .fetch_all(&mut *connection)
        .await
        .map_err(repository_error)?;
    let publisher_ids = sqlx::query_scalar(
        "SELECT publisher_id FROM books WHERE id = ? AND publisher_id IS NOT NULL",
    )
    .bind(&id)
    .fetch_all(&mut *connection)
    .await
    .map_err(repository_error)?;
    Ok(BookLinks {
        author_ids,
        series_ids,
        tag_ids,
        publisher_ids,
    })
}

pub(crate) async fn remove_unlinked(
    connection: &mut SqliteConnection,
    links: &BookLinks,
) -> Result<(), DomainError> {
    let groups = [
        &links.author_ids,
        &links.series_ids,
        &links.tag_ids,
        &links.publisher_ids,
    ];
    for ((table, unlinked), ids) in UNLINKED_DELETES.into_iter().zip(groups) {
        for id in ids {
            sqlx::query(AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE id = ? AND {unlinked}"
            )))
            .bind(id)
            .execute(&mut *connection)
            .await
            .map_err(repository_error)?;
        }
    }
    Ok(())
}

async fn series_in_transaction(
    connection: &mut SqliteConnection,
    placement: &SeriesPlacement,
) -> Result<Series, DomainError> {
    let existing = sqlx::query("SELECT id, name, sort_name FROM series WHERE name = ?")
        .bind(&placement.name)
        .fetch_optional(&mut *connection)
        .await
        .map_err(repository_error)?;
    if let Some(row) = existing {
        return Ok(Series {
            id: parse_uuid(&row.get::<String, _>("id"))?,
            name: row.get("name"),
            sort_name: row.get("sort_name"),
        });
    }
    let series = Series {
        id: Uuid::new_v4(),
        name: placement.name.clone(),
        sort_name: placement
            .sort_name
            .clone()
            .unwrap_or_else(|| placement.name.clone()),
    };
    sqlx::query("INSERT INTO series (id, name, sort_name) VALUES (?, ?, ?)")
        .bind(series.id.to_string())
        .bind(&series.name)
        .bind(&series.sort_name)
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    Ok(series)
}

async fn tag_in_transaction(
    connection: &mut SqliteConnection,
    name: &str,
) -> Result<Tag, DomainError> {
    let existing = sqlx::query("SELECT id, name FROM tags WHERE name = ?")
        .bind(name)
        .fetch_optional(&mut *connection)
        .await
        .map_err(repository_error)?;
    if let Some(row) = existing {
        return Ok(Tag {
            id: parse_uuid(&row.get::<String, _>("id"))?,
            name: row.get("name"),
        });
    }
    let tag = Tag {
        id: Uuid::new_v4(),
        name: name.to_string(),
    };
    sqlx::query("INSERT INTO tags (id, name) VALUES (?, ?)")
        .bind(tag.id.to_string())
        .bind(&tag.name)
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    Ok(tag)
}

pub(crate) async fn resolve_classification(
    connection: &mut SqliteConnection,
    classification: &Classification,
) -> Result<(Option<SeriesEntry>, Vec<Tag>), DomainError> {
    let series = match &classification.series {
        Some(placement) => Some(SeriesEntry {
            series: series_in_transaction(connection, placement).await?,
            index: placement.index,
        }),
        None => None,
    };
    let mut tags = Vec::with_capacity(classification.tags.items().len());
    for name in classification.tags.items() {
        tags.push(tag_in_transaction(connection, name).await?);
    }
    tags.sort_by_key(|tag| tag.name.to_lowercase());
    Ok((series, tags))
}

pub(crate) async fn write_classification(
    connection: &mut SqliteConnection,
    book_id: Uuid,
    series: &Option<SeriesEntry>,
    tags: &[Tag],
) -> Result<(), DomainError> {
    let id = book_id.to_string();
    sqlx::query("UPDATE books SET series_id = ?, series_index = ? WHERE id = ?")
        .bind(series.as_ref().map(|entry| entry.series.id.to_string()))
        .bind(series.as_ref().map(|entry| entry.index.value()))
        .bind(&id)
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    sqlx::query("DELETE FROM book_tags WHERE book_id = ?")
        .bind(&id)
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    for tag in tags {
        sqlx::query("INSERT INTO book_tags (book_id, tag_id) VALUES (?, ?)")
            .bind(&id)
            .bind(tag.id.to_string())
            .execute(&mut *connection)
            .await
            .map_err(repository_error)?;
    }
    Ok(())
}

pub(crate) fn series_from_json(raw: Option<String>) -> Result<Option<SeriesEntry>, DomainError> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let (id, name, sort_name, index): (String, String, String, f64) = serde_json::from_str(&raw)
        .map_err(|e| DomainError::RepositoryError(format!("Invalid series: {e}")))?;
    Ok(Some(SeriesEntry {
        series: Series {
            id: parse_uuid(&id)?,
            name,
            sort_name,
        },
        index: SeriesIndex::new(index)?,
    }))
}

pub(crate) fn tags_from_json(raw: &str) -> Result<Vec<Tag>, DomainError> {
    let rows: Vec<(String, String)> = serde_json::from_str(raw)
        .map_err(|e| DomainError::RepositoryError(format!("Invalid tag list: {e}")))?;
    rows.into_iter()
        .map(|(id, name)| {
            Ok(Tag {
                id: parse_uuid(&id)?,
                name,
            })
        })
        .collect()
}

async fn publisher_in_transaction(
    connection: &mut SqliteConnection,
    name: &str,
) -> Result<(String, String), DomainError> {
    let existing = sqlx::query("SELECT id, name FROM publishers WHERE name = ?")
        .bind(name)
        .fetch_optional(&mut *connection)
        .await
        .map_err(repository_error)?;
    if let Some(row) = existing {
        return Ok((row.get("id"), row.get("name")));
    }
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO publishers (id, name) VALUES (?, ?)")
        .bind(&id)
        .bind(name)
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    Ok((id, name.to_string()))
}

async fn write_publication(
    connection: &mut SqliteConnection,
    book_id: Uuid,
    publication: &Publication,
) -> Result<Option<String>, DomainError> {
    let id = book_id.to_string();
    let (publisher_id, stored_publisher) = match publication.publisher.as_deref() {
        Some(name) => {
            let (publisher_id, stored_name) = publisher_in_transaction(connection, name).await?;
            (Some(publisher_id), Some(stored_name))
        }
        None => (None, None),
    };
    sqlx::query("UPDATE books SET publisher_id = ?, published = ? WHERE id = ?")
        .bind(publisher_id)
        .bind(publication.published.as_ref().map(PartialDate::as_str))
        .bind(&id)
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    for table in ["book_languages", "book_identifiers"] {
        sqlx::query(AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE book_id = ?"
        )))
        .bind(&id)
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    }
    for (position, language) in publication.languages.iter().enumerate() {
        sqlx::query("INSERT INTO book_languages (book_id, lang_code, position) VALUES (?, ?, ?)")
            .bind(&id)
            .bind(language.code())
            .bind(
                i64::try_from(position)
                    .map_err(|_| DomainError::ValidationError("Too many languages".to_string()))?,
            )
            .execute(&mut *connection)
            .await
            .map_err(repository_error)?;
    }
    for identifier in &publication.identifiers {
        sqlx::query("INSERT INTO book_identifiers (book_id, scheme, value) VALUES (?, ?, ?)")
            .bind(&id)
            .bind(&identifier.scheme)
            .bind(&identifier.value)
            .execute(&mut *connection)
            .await
            .map_err(repository_error)?;
    }
    Ok(stored_publisher)
}

pub(crate) async fn write_book_details(
    connection: &mut SqliteConnection,
    book: &Book,
) -> Result<Option<String>, DomainError> {
    sqlx::query(
        "UPDATE books SET title = ?, title_sort = ?, description = ?, cover_path = ?, created_at = ? WHERE id = ?",
    )
    .bind(&book.title)
    .bind(&book.title_sort)
    .bind(&book.description)
    .bind(&book.cover_path)
    .bind(book.created_at.to_rfc3339())
    .bind(book.id.to_string())
    .execute(&mut *connection)
    .await
    .map_err(repository_error)?;
    write_contributors(connection, book.id, &book.contributors).await?;
    write_classification(connection, book.id, &book.series, &book.tags).await?;
    write_publication(connection, book.id, &book.publication).await
}

pub(crate) async fn insert_book(
    connection: &mut SqliteConnection,
    book: &Book,
) -> Result<Option<String>, DomainError> {
    sqlx::query("INSERT INTO books (id, title, title_sort, author_sort, created_at) VALUES (?, ?, ?, '', ?)")
        .bind(book.id.to_string())
        .bind(&book.title)
        .bind(&book.title_sort)
        .bind(book.created_at.to_rfc3339())
        .execute(&mut *connection)
        .await
        .map_err(repository_error)?;
    write_book_details(connection, book).await
}

pub(crate) fn publication_from_row(row: &SqliteRow) -> Result<Publication, DomainError> {
    let corrupt = |what: &str, error: String| {
        DomainError::RepositoryError(format!("Invalid {what}: {error}"))
    };
    let languages: Vec<String> = serde_json::from_str(row.get("languages_json"))
        .map_err(|e| corrupt("language list", e.to_string()))?;
    let identifiers: Vec<(String, String)> = serde_json::from_str(row.get("identifiers_json"))
        .map_err(|e| corrupt("identifier list", e.to_string()))?;
    let published: Option<String> = row.get("published");
    let publisher: Option<String> = row.get("publisher_name");
    Publication::new(
        publisher.as_deref(),
        published.as_deref().map(PartialDate::parse).transpose()?,
        languages
            .iter()
            .map(|code| LanguageCode::parse(code))
            .collect::<Result<_, _>>()?,
        identifiers
            .iter()
            .map(|(scheme, value)| Identifier::new(scheme, value))
            .collect::<Result<_, _>>()?,
    )
}
