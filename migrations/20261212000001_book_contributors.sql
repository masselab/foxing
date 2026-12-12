ALTER TABLE authors ADD COLUMN sort_name TEXT;

CREATE TABLE books_rebuilt (
    id TEXT PRIMARY KEY NOT NULL,
    title TEXT NOT NULL,
    author_sort TEXT NOT NULL,
    description TEXT,
    cover_path TEXT,
    created_at TEXT NOT NULL
);

INSERT INTO books_rebuilt (id, title, author_sort, description, cover_path, created_at)
SELECT b.id, b.title, a.name, b.description, b.cover_path, b.created_at
FROM books b JOIN authors a ON a.id = b.author_id;

CREATE TABLE book_contributors (
    book_id TEXT NOT NULL REFERENCES books_rebuilt(id) ON DELETE CASCADE,
    author_id TEXT NOT NULL REFERENCES authors(id) ON DELETE RESTRICT,
    role TEXT NOT NULL CHECK (role IN ('aut', 'edt', 'trl', 'ill', 'ctb')),
    position INTEGER NOT NULL CHECK (position >= 0),
    PRIMARY KEY (book_id, author_id, role),
    UNIQUE (book_id, position)
);

INSERT INTO book_contributors (book_id, author_id, role, position)
SELECT id, author_id, 'aut', 0 FROM books;

CREATE TABLE book_files_rebuilt (
    id TEXT PRIMARY KEY NOT NULL,
    book_id TEXT NOT NULL REFERENCES books_rebuilt(id) ON DELETE CASCADE,
    format TEXT NOT NULL,
    file_path TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    content_sha256 TEXT
);

INSERT INTO book_files_rebuilt (id, book_id, format, file_path, size_bytes, content_sha256)
SELECT id, book_id, format, file_path, size_bytes, content_sha256 FROM book_files;

DROP TABLE book_files;
DROP TABLE books;

ALTER TABLE books_rebuilt RENAME TO books;
ALTER TABLE book_files_rebuilt RENAME TO book_files;

CREATE INDEX idx_books_title_nocase_id ON books(title COLLATE NOCASE, id);
CREATE INDEX idx_books_created_at_id ON books(created_at, id);
CREATE INDEX idx_books_author_sort_nocase_id ON books(author_sort COLLATE NOCASE, id);
CREATE INDEX idx_book_contributors_author_id ON book_contributors(author_id, book_id);

CREATE UNIQUE INDEX ux_book_files_content_sha256 ON book_files(content_sha256);
CREATE UNIQUE INDEX ux_book_files_file_path ON book_files(file_path);
CREATE INDEX idx_book_files_book_id_format ON book_files(book_id, format);
