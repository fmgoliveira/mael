-- Aliases the person does not want in the From list.
ALTER TABLE identity ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
