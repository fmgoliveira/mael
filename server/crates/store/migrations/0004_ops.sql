-- Idempotency log for client operations (kept 7 days).
CREATE TABLE op_log (
    id         TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    outcome    TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX op_log_age ON op_log (created_at);
