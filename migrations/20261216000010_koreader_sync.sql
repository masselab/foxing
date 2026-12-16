ALTER TABLE app_passwords ADD COLUMN koreader_key_hash TEXT;
ALTER TABLE app_passwords ADD COLUMN koreader_compact_key_hash TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_app_passwords_koreader_key
    ON app_passwords(koreader_key_hash);
CREATE UNIQUE INDEX IF NOT EXISTS idx_app_passwords_koreader_compact_key
    ON app_passwords(koreader_compact_key_hash);

CREATE TABLE IF NOT EXISTS koreader_progress (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    document TEXT NOT NULL,
    progress TEXT NOT NULL,
    percentage REAL NOT NULL,
    device TEXT NOT NULL,
    device_id TEXT,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, document)
);
