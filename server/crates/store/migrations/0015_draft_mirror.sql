-- Two-way draft sync: where a Mael draft is mirrored in the provider's Drafts folder.
-- `mirror_state`: '' not mirrored yet, 'appending' a copy is being stored, 'linked' the copy is
-- known (mirror_mailbox_id, mirror_remote_id), 'unlinked' stored but its id not seen yet,
-- 'none' the account has no Drafts folder.
ALTER TABLE draft ADD COLUMN mirror_state TEXT NOT NULL DEFAULT '';
ALTER TABLE draft ADD COLUMN mirror_mailbox_id TEXT;
ALTER TABLE draft ADD COLUMN mirror_remote_id TEXT;
ALTER TABLE draft ADD COLUMN mirror_rev INTEGER NOT NULL DEFAULT 0;
CREATE INDEX draft_mirror ON draft (mirror_mailbox_id, mirror_remote_id);
