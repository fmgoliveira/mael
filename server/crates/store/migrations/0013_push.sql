-- Push tokens (FCM registration tokens) of signed-in devices. Server-local: not part of the
-- change feed. One token per device; a revoked or deleted device is skipped when sending.
CREATE TABLE push_token (
    device_id  TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    token      TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX push_token_user ON push_token (user_id);
