CREATE TABLE reading_status (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    book_id TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK (status IN ('want_to_read', 'reading', 'read', 'abandoned')),
    updated_at TEXT NOT NULL,
    PRIMARY KEY (user_id, book_id)
);

CREATE INDEX idx_reading_status_book_id ON reading_status(book_id);
