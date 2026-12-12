CREATE TABLE publishers (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE book_languages (
    book_id TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    lang_code TEXT NOT NULL CHECK (length(lang_code) = 3),
    position INTEGER NOT NULL,
    PRIMARY KEY (book_id, lang_code),
    UNIQUE (book_id, position)
);

CREATE INDEX idx_book_languages_lang_code ON book_languages(lang_code, book_id);

CREATE TABLE book_identifiers (
    book_id TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    scheme TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (book_id, scheme)
);

CREATE INDEX idx_book_identifiers_scheme_value ON book_identifiers(scheme, value);

ALTER TABLE books ADD COLUMN publisher_id TEXT REFERENCES publishers(id) ON DELETE RESTRICT;
ALTER TABLE books ADD COLUMN published TEXT
    CHECK (published IS NULL OR published GLOB '[0-9][0-9][0-9][0-9]*');
ALTER TABLE books ADD COLUMN title_sort TEXT NOT NULL DEFAULT '';

UPDATE books SET title_sort = title;

DROP INDEX idx_books_title_nocase_id;
CREATE INDEX idx_books_title_sort_nocase_id ON books(title_sort COLLATE NOCASE, id);
CREATE INDEX idx_books_publisher_id ON books(publisher_id);
