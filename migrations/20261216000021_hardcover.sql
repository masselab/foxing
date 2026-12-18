CREATE TABLE hardcover_accounts (
    user_id TEXT PRIMARY KEY NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    hardcover_user_id INTEGER NOT NULL,
    username TEXT NOT NULL,
    access_token TEXT NOT NULL,
    refresh_token TEXT,
    expires_at TEXT,
    connected_at TEXT NOT NULL,
    last_sync_at TEXT,
    last_sent INTEGER NOT NULL DEFAULT 0,
    last_without_isbn INTEGER NOT NULL DEFAULT 0,
    last_not_found INTEGER NOT NULL DEFAULT 0,
    last_failed INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE hardcover_books (
    user_id TEXT NOT NULL REFERENCES hardcover_accounts(user_id) ON DELETE CASCADE,
    book_id TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    outcome TEXT NOT NULL CHECK (outcome IN ('sent', 'without_isbn', 'not_found')),
    hardcover_book_id INTEGER,
    edition_id INTEGER,
    user_book_id INTEGER,
    status_updated_at TEXT NOT NULL,
    PRIMARY KEY (user_id, book_id)
);

CREATE INDEX idx_hardcover_books_book_id ON hardcover_books(book_id);
