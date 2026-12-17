-- Mail scheduled with the provider's own "schedule send" (Gmail, Outlook): it sits in Sent with
-- a date in the future until the provider delivers it. It is kept here instead of in `message`,
-- so it shows in Scheduled and not in Sent or conversations. Read-only: providers offer no way
-- to edit or cancel it through their API.
CREATE TABLE provider_scheduled (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL,
    account_id  TEXT NOT NULL,
    mailbox_id  TEXT NOT NULL,
    remote_id   TEXT NOT NULL,
    send_at     INTEGER NOT NULL,
    headers     TEXT NOT NULL,
    snippet     TEXT NOT NULL DEFAULT '',
    modseq      INTEGER NOT NULL DEFAULT 0,
    deleted     INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX provider_scheduled_remote ON provider_scheduled (mailbox_id, remote_id);
