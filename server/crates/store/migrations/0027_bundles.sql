-- Bundles (Receipts, Deliveries, Code & dev): a refinement of the Notifications category.
-- thread.bundle: NULL = not worked out yet (or not a notification), '' = no bundle,
-- otherwise 'receipts' | 'deliveries' | 'dev'.
ALTER TABLE thread ADD COLUMN bundle TEXT;
-- sender_policy.bundle: NULL = automatic, 'none' = never bundle, otherwise the bundle to use.
ALTER TABLE sender_policy ADD COLUMN bundle TEXT;
CREATE INDEX thread_unbundled ON thread (id) WHERE bundle IS NULL AND category = 'notifications' AND deleted = 0;
