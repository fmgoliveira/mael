-- Synced user settings (`set_setting` op). `id` is `<user_id>:<key>`.
DROP TABLE setting; -- the 0001 placeholder was never used

CREATE TABLE setting (
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    key        TEXT NOT NULL,
    value      TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    modseq     INTEGER NOT NULL DEFAULT 0,
    deleted    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX setting_user ON setting (user_id);

-- Files uploaded for drafts (attachments, pasted images). Content lives in the blob store.
CREATE TABLE upload (
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    filename   TEXT NOT NULL,
    mime       TEXT NOT NULL,
    size       INTEGER NOT NULL,
    blob_hash  TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
