-- Safe to operate: what the page for operations has to know.

-- E-mails that were given up, so that somebody can have them tried again.
ALTER TABLE notifications ADD COLUMN mail_failed BOOLEAN NOT NULL DEFAULT FALSE;
UPDATE notifications SET mail_failed = TRUE
WHERE mail_at IS NULL AND mail_attempts >= 12 AND read_at IS NULL;

-- Reserves the name under which the server itself looks at deadlines
-- (PRESERVE-07).
INSERT INTO users (name, display_name, service, created_at)
VALUES ('retention', 'Retention deadlines', TRUE, now())
ON CONFLICT DO NOTHING;
