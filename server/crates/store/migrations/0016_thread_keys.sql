-- Conversations follow the provider's own ids where it has them (Gmail threadId, Graph
-- conversationId). `thread_key` is that id; NULL for IMAP, which threads by headers.
ALTER TABLE message ADD COLUMN thread_key TEXT;
CREATE INDEX message_thread_key ON message (account_id, thread_key);
-- Version of the threading rules the account's stored conversations were built with. Accounts
-- below the current version are re-threaded once (thread keys fetched, wrong merges split).
ALTER TABLE account ADD COLUMN threading_version INTEGER NOT NULL DEFAULT 0;
