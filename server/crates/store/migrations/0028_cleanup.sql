-- Newsletter cleanup: when Mael unsubscribed from a sender (shown as "Unsubscribed").
ALTER TABLE sender_policy ADD COLUMN unsubscribed_at INTEGER;
-- The sender aggregate reads newsletter conversations and their messages by thread.
CREATE INDEX IF NOT EXISTS thread_newsletter ON thread (user_id, category, deleted);
