-- Pending OAuth sign-ins. `state` is the one-time secret in the redirect round trip.
CREATE TABLE oauth_state (
    state      TEXT PRIMARY KEY,
    user_id    TEXT NOT NULL,
    provider   TEXT NOT NULL,
    verifier   TEXT NOT NULL,
    account_id TEXT,
    created_at INTEGER NOT NULL
);
