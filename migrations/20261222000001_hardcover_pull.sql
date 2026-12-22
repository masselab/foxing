ALTER TABLE hardcover_accounts ADD COLUMN pulled_through TEXT;
ALTER TABLE hardcover_accounts ADD COLUMN last_received INTEGER NOT NULL DEFAULT 0;
