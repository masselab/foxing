ALTER TABLE book_files ADD COLUMN content_sha256 TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS ux_book_files_content_sha256 ON book_files(content_sha256);
CREATE UNIQUE INDEX IF NOT EXISTS ux_book_files_file_path ON book_files(file_path);
CREATE INDEX IF NOT EXISTS idx_book_files_format ON book_files(format);
