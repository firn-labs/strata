-- Notifications (PRESERVE-07, WORKFLOW-04), connections to other systems
-- (WORKFLOW-09), and text recognition (CAPTURE-05).

-- Where notifications go besides Strata itself.
ALTER TABLE users ADD COLUMN email TEXT;

CREATE TABLE notifications (
    id            BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    person        TEXT NOT NULL REFERENCES users,
    -- What this is about, chosen by the sender: the same news reaches nobody
    -- twice, however often it is sent.
    key           TEXT NOT NULL,
    kind          TEXT NOT NULL,
    subject       TEXT NOT NULL,
    text          TEXT NOT NULL,
    -- Not a reference: the document may be deleted.
    document      UUID,
    task          UUID,
    created_at    TIMESTAMPTZ NOT NULL,
    read_at       TIMESTAMPTZ,
    -- When to try sending the e-mail. NULL: nothing to send.
    mail_at       TIMESTAMPTZ,
    mail_attempts INTEGER NOT NULL DEFAULT 0,
    UNIQUE (person, key)
);

CREATE INDEX notifications_mail ON notifications (mail_at) WHERE mail_at IS NOT NULL;
CREATE INDEX notifications_unread ON notifications (person) WHERE read_at IS NULL;

-- The systems flows may call, each with what Strata identifies itself with
-- there.
CREATE TABLE connections (
    name            TEXT PRIMARY KEY,
    url             TEXT NOT NULL,
    -- May be in the internal network.
    private_network BOOLEAN NOT NULL,
    -- Whose flows may use it.
    access          JSONB NOT NULL,
    -- Names of the secret headers; their values are encrypted in `sealed`.
    secrets         TEXT[] NOT NULL,
    sealed          BYTEA NOT NULL,
    changed_by      TEXT NOT NULL,
    changed_at      TIMESTAMPTZ NOT NULL
);

ALTER TABLE text_extractions DROP CONSTRAINT text_extractions_outcome_check;
ALTER TABLE text_extractions ADD CHECK (outcome IN
    ('running', 'recognizing', 'stored', 'empty', 'unsupported', 'failed'));

-- Whether any of the text was recognized in images, and may have mistakes.
ALTER TABLE document_texts ADD COLUMN recognized BOOLEAN NOT NULL DEFAULT FALSE;

-- Scans that could not be read before get another chance.
DELETE FROM text_extractions WHERE outcome IN ('empty', 'unsupported');
