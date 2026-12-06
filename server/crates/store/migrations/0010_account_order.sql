-- Accounts are shown in an order the person chooses; new accounts go last.
ALTER TABLE account ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
UPDATE account SET position = (
    SELECT COUNT(*) FROM account b
    WHERE b.user_id = account.user_id
      AND (b.created_at < account.created_at OR (b.created_at = account.created_at AND b.id < account.id))
);
