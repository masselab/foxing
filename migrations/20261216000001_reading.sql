CREATE TABLE reading_progress (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    file_id TEXT NOT NULL REFERENCES book_files(id) ON DELETE CASCADE,
    percentage REAL NOT NULL CHECK (percentage >= 0 AND percentage <= 1),
    chapter INTEGER CHECK (chapter >= 0),
    chapter_progress REAL CHECK (chapter_progress >= 0 AND chapter_progress <= 1),
    updated_at TEXT NOT NULL,
    PRIMARY KEY (user_id, file_id),
    CHECK ((chapter IS NULL) = (chapter_progress IS NULL))
);

CREATE INDEX idx_reading_progress_file_id ON reading_progress(file_id);

CREATE TABLE reading_bookmarks (
    id TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    file_id TEXT NOT NULL REFERENCES book_files(id) ON DELETE CASCADE,
    chapter INTEGER NOT NULL CHECK (chapter >= 0),
    chapter_progress REAL NOT NULL CHECK (chapter_progress >= 0 AND chapter_progress <= 1),
    label TEXT NOT NULL CHECK (length(trim(label)) > 0),
    created_at TEXT NOT NULL
);

CREATE INDEX idx_reading_bookmarks_owner_file ON reading_bookmarks(user_id, file_id, chapter, chapter_progress);
CREATE INDEX idx_reading_bookmarks_file_id ON reading_bookmarks(file_id);
