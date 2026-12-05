-- Mael schema v1 (PLAN §4.2). Every table carries user_id (single user today, multi-user ready).
-- Mutable synced rows carry `modseq` (global monotonic change counter) and a `deleted` tombstone.

CREATE TABLE counter (
    name  TEXT PRIMARY KEY,
    value INTEGER NOT NULL
);
INSERT INTO counter (name, value) VALUES ('modseq', 0);

CREATE TABLE user (
    id            TEXT PRIMARY KEY,
    email         TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    totp_secret   BLOB,
    created_at    INTEGER NOT NULL,
    modseq        INTEGER NOT NULL DEFAULT 0,
    deleted       INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE device (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL,
    name         TEXT NOT NULL,
    platform     TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    last_seen_at INTEGER,
    revoked_at   INTEGER,
    modseq       INTEGER NOT NULL DEFAULT 0,
    deleted      INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX device_user ON device (user_id);

-- One row per device login. Tokens are opaque random strings; only their SHA-256 is stored.
CREATE TABLE session (
    id                 TEXT PRIMARY KEY,
    user_id            TEXT NOT NULL,
    device_id          TEXT NOT NULL,
    access_hash        TEXT NOT NULL,
    access_expires_at  INTEGER NOT NULL,
    refresh_hash       TEXT NOT NULL,
    prev_refresh_hash  TEXT,
    refresh_expires_at INTEGER NOT NULL,
    created_at         INTEGER NOT NULL,
    modseq             INTEGER NOT NULL DEFAULT 0,
    deleted            INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX session_access ON session (access_hash);
CREATE INDEX session_refresh ON session (refresh_hash);
CREATE INDEX session_prev_refresh ON session (prev_refresh_hash);
CREATE INDEX session_device ON session (device_id);

CREATE TABLE account (
    id            TEXT PRIMARY KEY,
    user_id       TEXT NOT NULL,
    name          TEXT NOT NULL,
    email         TEXT NOT NULL,
    provider      TEXT NOT NULL,
    color         INTEGER NOT NULL,
    config        TEXT NOT NULL DEFAULT '{}',
    status        TEXT NOT NULL DEFAULT 'syncing',
    status_detail TEXT,
    created_at    INTEGER NOT NULL DEFAULT 0,
    modseq        INTEGER NOT NULL DEFAULT 0,
    deleted       INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX account_user ON account (user_id);

-- Sealed (AES-256-GCM) provider credentials: IMAP password, OAuth refresh token.
CREATE TABLE account_secret (
    account_id TEXT NOT NULL,
    kind       TEXT NOT NULL,
    user_id    TEXT NOT NULL,
    sealed     BLOB NOT NULL,
    PRIMARY KEY (account_id, kind)
);

CREATE TABLE identity (
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    account_id TEXT NOT NULL,
    name       TEXT NOT NULL,
    email      TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    modseq     INTEGER NOT NULL DEFAULT 0,
    deleted    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX identity_account ON identity (account_id);

CREATE TABLE mailbox (
    id           TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL,
    account_id   TEXT NOT NULL,
    name         TEXT NOT NULL,
    role         TEXT NOT NULL,
    parent_id    TEXT,
    remote_id    TEXT NOT NULL,
    cursor       TEXT,
    unread_count INTEGER NOT NULL DEFAULT 0,
    total_count  INTEGER NOT NULL DEFAULT 0,
    modseq       INTEGER NOT NULL DEFAULT 0,
    deleted      INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX mailbox_remote ON mailbox (account_id, remote_id);

CREATE TABLE thread (
    id              TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL,
    account_id      TEXT NOT NULL,
    subject         TEXT NOT NULL,
    participants    TEXT NOT NULL DEFAULT '[]',
    snippet         TEXT NOT NULL DEFAULT '',
    last_date       INTEGER NOT NULL,
    unread          INTEGER NOT NULL DEFAULT 0,
    pinned          INTEGER NOT NULL DEFAULT 0,
    category        TEXT NOT NULL DEFAULT 'people',
    labels          TEXT NOT NULL DEFAULT '[]',
    has_attachments INTEGER NOT NULL DEFAULT 0,
    message_count   INTEGER NOT NULL DEFAULT 0,
    modseq          INTEGER NOT NULL DEFAULT 0,
    deleted         INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX thread_list ON thread (user_id, deleted, last_date DESC);
CREATE INDEX thread_account ON thread (account_id, last_date DESC);

CREATE TABLE message (
    id              TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL,
    account_id      TEXT NOT NULL,
    thread_id       TEXT NOT NULL,
    msgid_header    TEXT,
    in_reply_to     TEXT,
    refs            TEXT NOT NULL DEFAULT '[]',
    subject         TEXT NOT NULL DEFAULT '',
    from_addrs      TEXT NOT NULL DEFAULT '[]',
    to_addrs        TEXT NOT NULL DEFAULT '[]',
    cc_addrs        TEXT NOT NULL DEFAULT '[]',
    bcc_addrs       TEXT NOT NULL DEFAULT '[]',
    reply_to_addrs  TEXT NOT NULL DEFAULT '[]',
    date            INTEGER NOT NULL,
    seen            INTEGER NOT NULL DEFAULT 0,
    flagged         INTEGER NOT NULL DEFAULT 0,
    draft           INTEGER NOT NULL DEFAULT 0,
    answered        INTEGER NOT NULL DEFAULT 0,
    snippet         TEXT NOT NULL DEFAULT '',
    has_attachments INTEGER NOT NULL DEFAULT 0,
    size            INTEGER NOT NULL DEFAULT 0,
    raw_blob        TEXT,
    html_blob       TEXT,
    text_blob       TEXT,
    modseq          INTEGER NOT NULL DEFAULT 0,
    deleted         INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX message_thread ON message (thread_id, date);
CREATE INDEX message_msgid ON message (account_id, msgid_header);

-- Which mailboxes a message is in, with the provider's per-mailbox id (IMAP UID as text, Gmail id, ...).
CREATE TABLE message_mailbox (
    message_id TEXT NOT NULL,
    mailbox_id TEXT NOT NULL,
    user_id    TEXT NOT NULL,
    remote_id  TEXT,
    PRIMARY KEY (message_id, mailbox_id)
);
CREATE INDEX message_mailbox_box ON message_mailbox (mailbox_id, remote_id);

CREATE TABLE attachment (
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    message_id TEXT NOT NULL,
    part_id    TEXT NOT NULL,
    filename   TEXT,
    mime       TEXT NOT NULL,
    size       INTEGER NOT NULL DEFAULT 0,
    content_id TEXT,
    inline     INTEGER NOT NULL DEFAULT 0,
    blob_hash  TEXT
);
CREATE INDEX attachment_message ON attachment (message_id);

CREATE TABLE contact (
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    email      TEXT NOT NULL,
    name       TEXT,
    last_used  INTEGER NOT NULL DEFAULT 0,
    use_count  INTEGER NOT NULL DEFAULT 0,
    modseq     INTEGER NOT NULL DEFAULT 0,
    deleted    INTEGER NOT NULL DEFAULT 0,
    UNIQUE (user_id, email)
);

CREATE TABLE draft (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL,
    account_id  TEXT NOT NULL,
    identity_id TEXT,
    data        TEXT NOT NULL,
    updated_at  INTEGER NOT NULL,
    modseq      INTEGER NOT NULL DEFAULT 0,
    deleted     INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE outbox (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL,
    account_id  TEXT NOT NULL,
    draft_id    TEXT,
    identity_id TEXT,
    send_at     INTEGER NOT NULL,
    state       TEXT NOT NULL,
    attempts    INTEGER NOT NULL DEFAULT 0,
    last_error  TEXT,
    mime_blob   TEXT,
    created_at  INTEGER NOT NULL,
    modseq      INTEGER NOT NULL DEFAULT 0,
    deleted     INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX outbox_due ON outbox (state, send_at);

CREATE TABLE signature (
    id      TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    name    TEXT NOT NULL,
    html    TEXT NOT NULL,
    modseq  INTEGER NOT NULL DEFAULT 0,
    deleted INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE template (
    id      TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    name    TEXT NOT NULL,
    html    TEXT NOT NULL,
    modseq  INTEGER NOT NULL DEFAULT 0,
    deleted INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE snooze (
    thread_id TEXT PRIMARY KEY,
    user_id   TEXT NOT NULL,
    until     INTEGER NOT NULL,
    modseq    INTEGER NOT NULL DEFAULT 0,
    deleted   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX snooze_due ON snooze (until);

CREATE TABLE reminder (
    id        TEXT PRIMARY KEY,
    user_id   TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    due_at    INTEGER NOT NULL,
    modseq    INTEGER NOT NULL DEFAULT 0,
    deleted   INTEGER NOT NULL DEFAULT 0
);

-- Mael-only state: survives provider resync because providers never write it.
CREATE TABLE pin (
    thread_id TEXT PRIMARY KEY,
    user_id   TEXT NOT NULL,
    pinned_at INTEGER NOT NULL,
    modseq    INTEGER NOT NULL DEFAULT 0,
    deleted   INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE view (
    id      TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    name    TEXT NOT NULL,
    query   TEXT NOT NULL,
    modseq  INTEGER NOT NULL DEFAULT 0,
    deleted INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE rule (
    id      TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    body    TEXT NOT NULL,
    modseq  INTEGER NOT NULL DEFAULT 0,
    deleted INTEGER NOT NULL DEFAULT 0
);

-- Per-sender overrides: category, allow or block (Gatekeeper).
CREATE TABLE sender_policy (
    user_id  TEXT NOT NULL,
    email    TEXT NOT NULL,
    category TEXT,
    policy   TEXT NOT NULL DEFAULT 'none',
    modseq   INTEGER NOT NULL DEFAULT 0,
    deleted  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, email)
);

CREATE TABLE setting (
    user_id TEXT NOT NULL,
    key     TEXT NOT NULL,
    value   TEXT NOT NULL,
    modseq  INTEGER NOT NULL DEFAULT 0,
    deleted INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, key)
);

-- One row per entity, holding the modseq of its latest change. Paging by modseq therefore
-- returns every changed entity exactly once, in its current state.
CREATE TABLE change_log (
    entity  TEXT NOT NULL,
    id      TEXT NOT NULL,
    user_id TEXT NOT NULL,
    modseq  INTEGER NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (entity, id)
);
CREATE INDEX change_log_since ON change_log (user_id, modseq);
