DROP INDEX IF EXISTS idx_book_files_format;

CREATE INDEX IF NOT EXISTS idx_book_files_book_id_format ON book_files(book_id, format);
