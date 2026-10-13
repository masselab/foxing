DROP INDEX IF EXISTS idx_books_title;
DROP INDEX IF EXISTS idx_books_author_id;

CREATE INDEX IF NOT EXISTS idx_books_title_nocase_id ON books(title COLLATE NOCASE, id);
CREATE INDEX IF NOT EXISTS idx_books_created_at_id ON books(created_at, id);
CREATE INDEX IF NOT EXISTS idx_books_author_id_id ON books(author_id, id);
CREATE INDEX IF NOT EXISTS idx_authors_name_nocase_id ON authors(name COLLATE NOCASE, id);
