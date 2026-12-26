-- One-time login or verification code found in a notification mail. Short-lived: the scheduler
-- clears it 30 minutes after the message date (job 'code_expiry'), so codes do not live in the
-- database.
ALTER TABLE message ADD COLUMN code TEXT;
-- The newest fresh code of a conversation, for list rows and notifications.
ALTER TABLE thread ADD COLUMN code TEXT;
