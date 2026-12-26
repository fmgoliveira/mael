-- Private notes on conversations. Local only: never sent to a provider or in any outgoing mail.
-- The text is mirrored onto `thread.note`, which is what clients and search read; changes reach
-- clients through the thread's change-log entry, so `modseq` here is only bookkeeping.
CREATE TABLE thread_note (
    thread_id  TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    text       TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    modseq     INTEGER NOT NULL DEFAULT 0,
    deleted    INTEGER NOT NULL DEFAULT 0
);
ALTER TABLE thread ADD COLUMN note TEXT;
