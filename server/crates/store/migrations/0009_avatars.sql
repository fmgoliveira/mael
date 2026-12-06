-- Sender pictures fetched from the providers' address books. A row without bytes means "looked, none".
CREATE TABLE avatar (
    user_id      TEXT NOT NULL,
    email        TEXT NOT NULL,
    content_type TEXT,
    bytes        BLOB,
    fetched_at   INTEGER NOT NULL,
    PRIMARY KEY (user_id, email)
);
