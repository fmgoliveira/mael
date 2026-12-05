-- Replay protection for TOTP codes: the highest 30-second step already accepted.
ALTER TABLE user ADD COLUMN totp_last_step INTEGER NOT NULL DEFAULT 0;

-- Security audit trail: logins, failures, refresh-token reuse, device revocations.
CREATE TABLE audit_log (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT,
    at      INTEGER NOT NULL,
    kind    TEXT NOT NULL,
    detail  TEXT,
    ip      TEXT
);
CREATE INDEX audit_log_at ON audit_log (at);
