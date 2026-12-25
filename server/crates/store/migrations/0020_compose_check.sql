-- Pre-send checks (#119).

-- Which identity each recipient has been written to from: a derived cache like `contact`, rebuilt with it.
CREATE TABLE recipient_identity (
    user_id        TEXT NOT NULL,
    recipient      TEXT NOT NULL,
    domain         TEXT NOT NULL,
    identity_email TEXT NOT NULL,
    last_sent      INTEGER NOT NULL,
    sent_count     INTEGER NOT NULL,
    PRIMARY KEY (user_id, recipient, identity_email)
) WITHOUT ROWID;
CREATE INDEX recipient_identity_domain ON recipient_identity (user_id, domain);

-- Addresses the person said not to warn about again.
CREATE TABLE trusted_recipient (
    user_id TEXT NOT NULL,
    email   TEXT NOT NULL,
    PRIMARY KEY (user_id, email)
) WITHOUT ROWID;

-- First fill from the mail already stored (later ones come with each contacts rebuild).
INSERT INTO recipient_identity (user_id, recipient, domain, identity_email, last_sent, sent_count)
SELECT x.user_id, x.recipient, substr(x.recipient, instr(x.recipient, '@') + 1), x.sender, MAX(x.date), COUNT(*)
FROM (
    SELECT m.user_id AS user_id, m.date AS date,
           lower(json_extract(f.value, '$.email')) AS sender,
           lower(json_extract(r.value, '$.email')) AS recipient
    FROM message m, json_each(m.from_addrs) f, json_each(m.to_addrs) r
    WHERE m.deleted = 0 AND m.draft = 0
    UNION ALL
    SELECT m.user_id, m.date, lower(json_extract(f.value, '$.email')), lower(json_extract(r.value, '$.email'))
    FROM message m, json_each(m.from_addrs) f, json_each(m.cc_addrs) r
    WHERE m.deleted = 0 AND m.draft = 0
) x
WHERE x.recipient LIKE '%@%'
  AND x.sender IN (SELECT lower(i.email) FROM identity i WHERE i.user_id = x.user_id AND i.deleted = 0)
  AND x.recipient NOT IN (SELECT lower(i.email) FROM identity i WHERE i.user_id = x.user_id AND i.deleted = 0)
GROUP BY x.user_id, x.recipient, x.sender;
