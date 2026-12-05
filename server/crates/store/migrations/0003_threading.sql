-- Normalized subject and reply flag support subject-based threading fallback.
ALTER TABLE message ADD COLUMN subject_norm TEXT NOT NULL DEFAULT '';
ALTER TABLE message ADD COLUMN reply_like INTEGER NOT NULL DEFAULT 0;
CREATE INDEX message_subject ON message (account_id, subject_norm);
