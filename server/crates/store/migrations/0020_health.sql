-- Server health page (#125). All of this is server-local: none of it is part of the change feed.

-- When each mailbox last finished a sync pass.
CREATE TABLE mailbox_sync (
    mailbox_id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    synced_at  INTEGER NOT NULL
);
CREATE INDEX mailbox_sync_account ON mailbox_sync (account_id);

-- Provider throttling and quota hits. `detail` is the provider's error text, never mail content.
-- Pruned to 14 days.
CREATE TABLE sync_event (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL,
    kind       TEXT NOT NULL,
    detail     TEXT NOT NULL DEFAULT '',
    at         INTEGER NOT NULL
);
CREATE INDEX sync_event_account ON sync_event (account_id, at);
CREATE INDEX sync_event_at ON sync_event (at);

-- Outcome of push attempts: `sent`, `failed`, `token_gone` (per device) and `skipped` (per
-- arrival, no device). `reason` never contains mail content. Pruned to 14 days.
CREATE TABLE push_event (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id TEXT,
    outcome   TEXT NOT NULL,
    reason    TEXT NOT NULL DEFAULT '',
    at        INTEGER NOT NULL
);
CREATE INDEX push_event_device ON push_event (device_id, at);
CREATE INDEX push_event_at ON push_event (at);

-- When a job last failed (retry or permanent).
ALTER TABLE job ADD COLUMN last_error_at INTEGER;
