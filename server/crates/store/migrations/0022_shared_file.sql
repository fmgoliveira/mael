-- Files shared with a link anyone can open (#120). Only the SHA-256 of the 256-bit token is stored,
-- so a copy of the database does not hold working links.
CREATE TABLE shared_file (
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    blob_hash  TEXT NOT NULL,
    filename   TEXT NOT NULL,
    mime       TEXT NOT NULL,
    size       INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    revoked_at INTEGER,
    downloads  INTEGER NOT NULL DEFAULT 0,
    -- The draft the link was made for; unsent links are revoked with it.
    draft_id   TEXT,
    sent_at    INTEGER
);
CREATE INDEX shared_file_user ON shared_file (user_id, created_at DESC);
CREATE INDEX shared_file_draft ON shared_file (draft_id) WHERE draft_id IS NOT NULL;
CREATE INDEX shared_file_blob ON shared_file (blob_hash);
