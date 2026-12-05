-- Identities: where they came from and their default signatures.
ALTER TABLE identity ADD COLUMN kind TEXT NOT NULL DEFAULT 'primary';
ALTER TABLE identity ADD COLUMN signature_new TEXT;
ALTER TABLE identity ADD COLUMN signature_reply TEXT;

-- Templates get an optional subject.
ALTER TABLE template ADD COLUMN subject TEXT;

-- Saved views: filter in the search grammar, grouping, sorting, sidebar order.
ALTER TABLE view ADD COLUMN icon TEXT;
ALTER TABLE view ADD COLUMN group_by TEXT NOT NULL DEFAULT 'none';
ALTER TABLE view ADD COLUMN sort TEXT NOT NULL DEFAULT 'date_desc';
ALTER TABLE view ADD COLUMN position INTEGER NOT NULL DEFAULT 0;

-- Contacts: derived from mail history, merged with the provider's address book.
ALTER TABLE contact ADD COLUMN source TEXT NOT NULL DEFAULT 'history';
ALTER TABLE contact ADD COLUMN sent_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE contact ADD COLUMN recv_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE contact ADD COLUMN score REAL NOT NULL DEFAULT 0;
-- Provider-supplied names/addresses, kept apart so a history rebuild never loses them.
CREATE TABLE contact_provider (
    user_id    TEXT NOT NULL,
    account_id TEXT NOT NULL,
    email      TEXT NOT NULL,
    name       TEXT,
    PRIMARY KEY (account_id, email)
);
CREATE INDEX contact_suggest ON contact (user_id, deleted, score DESC);
