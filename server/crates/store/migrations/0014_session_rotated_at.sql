-- When the session's refresh token last rotated; bounds the grace window for a lost response.
ALTER TABLE session ADD COLUMN rotated_at INTEGER NOT NULL DEFAULT 0;
