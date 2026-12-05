-- Remote images fetched through the image proxy, keyed by the SHA-256 of the source URL.
CREATE TABLE img_cache (
    url_hash     TEXT PRIMARY KEY,
    blob_hash    TEXT NOT NULL,
    content_type TEXT NOT NULL,
    fetched_at   INTEGER NOT NULL
);
CREATE INDEX img_cache_age ON img_cache (fetched_at);
