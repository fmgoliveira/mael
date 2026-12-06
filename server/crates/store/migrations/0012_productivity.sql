-- M4: scheduler jobs, outbox (scheduled send + undo send), snooze and reminder state, Gatekeeper.

-- Persisted timed work. `(kind, key)` identifies the job, so scheduling the same thing twice
-- replaces it instead of running it twice.
CREATE TABLE job (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL,
    kind         TEXT NOT NULL,
    key          TEXT NOT NULL,
    run_at       INTEGER NOT NULL,
    payload      TEXT NOT NULL DEFAULT '{}',
    attempts     INTEGER NOT NULL DEFAULT 0,
    status       TEXT NOT NULL DEFAULT 'pending',
    locked_until INTEGER NOT NULL DEFAULT 0,
    last_error   TEXT,
    created_at   INTEGER NOT NULL,
    UNIQUE (kind, key)
);
CREATE INDEX job_due ON job (status, run_at);

-- The old outbox sketch was never used.
DROP TABLE outbox;
CREATE TABLE outbox (
    id                TEXT PRIMARY KEY,
    user_id           TEXT NOT NULL,
    account_id        TEXT NOT NULL,
    draft_id          TEXT NOT NULL,
    send_at           INTEGER NOT NULL,
    scheduled         INTEGER NOT NULL DEFAULT 0,
    state             TEXT NOT NULL DEFAULT 'queued',
    attempts          INTEGER NOT NULL DEFAULT 0,
    last_error        TEXT,
    mime_blob         TEXT,
    msgid_header      TEXT,
    remind_after_days INTEGER,
    created_at        INTEGER NOT NULL,
    modseq            INTEGER NOT NULL DEFAULT 0,
    deleted           INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX outbox_draft ON outbox (draft_id) WHERE deleted = 0;

-- Mael-only thread state, mirrored here for list queries (like `pinned`).
ALTER TABLE thread ADD COLUMN bumped_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE thread ADD COLUMN bump_reason TEXT;
ALTER TABLE thread ADD COLUMN snoozed_until INTEGER;
ALTER TABLE thread ADD COLUMN reminder_at INTEGER;
ALTER TABLE thread ADD COLUMN screened INTEGER NOT NULL DEFAULT 0;
ALTER TABLE thread ADD COLUMN muted INTEGER NOT NULL DEFAULT 0;

-- Follow-up reminders wait for a reply to a message we sent.
ALTER TABLE reminder ADD COLUMN account_id TEXT;
ALTER TABLE reminder ADD COLUMN msgid_header TEXT;
ALTER TABLE reminder ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0;
CREATE INDEX reminder_thread ON reminder (thread_id);
CREATE INDEX reminder_msgid ON reminder (account_id, msgid_header);

-- Snooze remembers where the messages came from.
ALTER TABLE snooze ADD COLUMN account_id TEXT;
