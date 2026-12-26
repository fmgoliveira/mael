-- Read-only calendar (#121). Server-local: not part of the change feed; clients ask the agenda API.
-- Descriptions and attendee lists are never stored (privacy, size); only a head count.

-- Whether an account's calendar is read. No row = the account was connected before calendar
-- access existed, so it must be reconnected once.
CREATE TABLE calendar_account (
    account_id TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    state      TEXT NOT NULL,           -- enabled | needs_reconnect
    synced_at  INTEGER,
    error      TEXT
);

CREATE TABLE calendar (
    id         TEXT PRIMARY KEY,         -- {account_id}:{remote_id}
    user_id    TEXT NOT NULL,
    account_id TEXT NOT NULL,
    remote_id  TEXT NOT NULL,
    name       TEXT NOT NULL,
    is_primary INTEGER NOT NULL DEFAULT 0,
    UNIQUE (account_id, remote_id)
);

-- Stable ids, etag, series id and calendar id are kept so a later write path can build on them.
CREATE TABLE calendar_event (
    id                TEXT PRIMARY KEY,   -- {calendar.id}:{provider_event_id}
    user_id           TEXT NOT NULL,
    account_id        TEXT NOT NULL,
    calendar_id       TEXT NOT NULL,
    provider_event_id TEXT NOT NULL,
    series_id         TEXT,
    etag              TEXT,
    title             TEXT NOT NULL DEFAULT '',
    start_ms          INTEGER NOT NULL,
    end_ms            INTEGER NOT NULL,
    tz                TEXT,
    all_day           INTEGER NOT NULL DEFAULT 0,
    location          TEXT,
    status            TEXT NOT NULL DEFAULT 'confirmed',   -- confirmed | tentative | cancelled
    response          TEXT NOT NULL DEFAULT 'none',
    busy              INTEGER NOT NULL DEFAULT 1,
    web_link          TEXT,
    attendee_count    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX calendar_event_time ON calendar_event (user_id, start_ms, end_ms);
CREATE INDEX calendar_event_cal ON calendar_event (calendar_id);
