-- Known trackers found in a message body (JSON array of {host, kind}); NULL until analysed.
ALTER TABLE message ADD COLUMN trackers TEXT;
-- Start-up analysis of already cached bodies finds its work through this index.
CREATE INDEX message_untracked ON message (id)
    WHERE trackers IS NULL AND html_blob IS NOT NULL AND deleted = 0;
