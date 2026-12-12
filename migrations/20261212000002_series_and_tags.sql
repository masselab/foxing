CREATE TABLE series (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    sort_name TEXT NOT NULL
);

CREATE TABLE tags (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE book_tags (
    book_id TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE RESTRICT,
    PRIMARY KEY (book_id, tag_id)
);

CREATE INDEX idx_book_tags_tag_id ON book_tags(tag_id, book_id);

ALTER TABLE books ADD COLUMN series_id TEXT REFERENCES series(id) ON DELETE RESTRICT;
ALTER TABLE books ADD COLUMN series_index REAL
    CHECK ((series_id IS NULL) = (series_index IS NULL) AND (series_index IS NULL OR series_index >= 0));

CREATE INDEX idx_books_series_id_index ON books(series_id, series_index, id);
