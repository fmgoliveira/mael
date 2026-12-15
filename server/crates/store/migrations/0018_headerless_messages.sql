-- Messages whose stored headers were wiped (no subject, sender, recipients or Message-ID): an
-- IMAP server's unsolicited flags-only FETCH was taken for a header fetch and overwrote them.
-- Sync finds these through this index and restores the headers from the full message.
CREATE INDEX message_headerless ON message (account_id)
    WHERE deleted = 0 AND subject = '' AND from_addrs = '[]' AND to_addrs = '[]'
        AND msgid_header IS NULL;
