CREATE TABLE IF NOT EXISTS cache_entries (
    request_key TEXT PRIMARY KEY NOT NULL,
    payload BLOB NOT NULL,
    fetched_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    validated_at INTEGER NOT NULL,
    etag TEXT,
    compatibility_date TEXT NOT NULL,
    last_error TEXT
);

CREATE INDEX IF NOT EXISTS cache_expiration_idx
    ON cache_entries(expires_at);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
);
