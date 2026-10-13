DELETE FROM devices
WHERE rowid NOT IN (
    SELECT MIN(rowid) FROM devices GROUP BY email COLLATE NOCASE
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_devices_email ON devices(email COLLATE NOCASE);
