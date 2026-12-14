-- One-off repairs run once at start-up; a row is deleted when its repair is done.
-- 'resync_drafts': copies of Mael drafts that Gmail gave a new Message-ID were stored as
-- messages (they lingered in conversations after sending). Drafts folders are synced again from
-- scratch so those copies are dropped.
CREATE TABLE repair_task (name TEXT PRIMARY KEY);
INSERT INTO repair_task (name) VALUES ('resync_drafts');
