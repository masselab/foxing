CREATE TABLE shelves (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    name_key TEXT NOT NULL,
    owner_id TEXT REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE UNIQUE INDEX ux_shelves_shared_name ON shelves(name_key) WHERE owner_id IS NULL;
CREATE UNIQUE INDEX ux_shelves_private_name ON shelves(owner_id, name_key) WHERE owner_id IS NOT NULL;

CREATE TABLE shelf_books (
    shelf_id TEXT NOT NULL REFERENCES shelves(id) ON DELETE CASCADE,
    book_id TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 0),
    added_at TEXT NOT NULL,
    PRIMARY KEY (shelf_id, book_id),
    UNIQUE (shelf_id, position)
);

CREATE INDEX idx_shelf_books_book_id ON shelf_books(book_id);
