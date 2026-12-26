-- Phishing hints for a message (JSON array of {kind, detail}); NULL until checked.
ALTER TABLE message ADD COLUMN warnings TEXT;
-- A sender the user trusts never gets hints.
ALTER TABLE sender_policy ADD COLUMN trusted INTEGER NOT NULL DEFAULT 0;
-- Start-up checking of already cached messages finds its work through this index.
CREATE INDEX message_unwarned ON message (id)
    WHERE warnings IS NULL AND raw_blob IS NOT NULL AND deleted = 0;
