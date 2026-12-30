-- Accounts, sessions, and folders with access lists (ACCESS-09, ACCESS-11).

-- Names are permanent: documents, access lists, and the audit trail refer to
-- people by name. An account is therefore disabled, never deleted.
CREATE TABLE users (
    name          TEXT PRIMARY KEY,
    display_name  TEXT NOT NULL,
    -- NULL: cannot sign in with a password.
    password_hash TEXT,
    administrator BOOLEAN NOT NULL DEFAULT FALSE,
    disabled      BOOLEAN NOT NULL DEFAULT FALSE,
    -- A Strata service, not a person.
    service       BOOLEAN NOT NULL DEFAULT FALSE,
    -- The account at the identity provider this one belongs to.
    sso_issuer    TEXT,
    sso_subject   TEXT,
    created_at    TIMESTAMPTZ NOT NULL,
    UNIQUE (sso_issuer, sso_subject)
);

INSERT INTO users (name, display_name, service, created_at)
VALUES ('workflow', 'Workflow engine', TRUE, now());

CREATE TABLE groups (
    name       TEXT PRIMARY KEY,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX groups_name ON groups (lower(name));

-- Memberships an administrator set and those taken over from the identity
-- provider are kept apart, so that a sign-in only ever replaces the latter.
CREATE TABLE group_members (
    group_name TEXT NOT NULL REFERENCES groups ON DELETE CASCADE,
    user_name  TEXT NOT NULL REFERENCES users,
    from_sso   BOOLEAN NOT NULL,
    PRIMARY KEY (group_name, user_name, from_sso)
);

CREATE INDEX group_members_user ON group_members (user_name);

-- Browser sessions, API tokens, and the tokens of Strata services. Only
-- hashes are stored: reading this table does not let anyone in.
CREATE TABLE tokens (
    id           UUID PRIMARY KEY,
    hash         BYTEA NOT NULL UNIQUE,
    user_name    TEXT NOT NULL REFERENCES users,
    kind         TEXT NOT NULL CHECK (kind IN ('session', 'api', 'service')),
    label        TEXT,
    -- Obtained through the identity provider.
    via_sso      BOOLEAN NOT NULL DEFAULT FALSE,
    created_at   TIMESTAMPTZ NOT NULL,
    last_used_at TIMESTAMPTZ NOT NULL,
    expires_at   TIMESTAMPTZ
);

CREATE INDEX tokens_user ON tokens (user_name);

-- Failed sign-ins per name, whether or not such an account exists, so that
-- the answer does not tell which names do.
CREATE TABLE login_attempts (
    name            TEXT PRIMARY KEY,
    failures        INTEGER NOT NULL,
    last_attempt_at TIMESTAMPTZ NOT NULL,
    blocked_until   TIMESTAMPTZ
);

-- Folders. Documents and subfolders point at the path, which follows when a
-- folder is renamed. `access` NULL means: as in the folder above.
CREATE TABLE folders (
    id         UUID PRIMARY KEY,
    path       TEXT NOT NULL UNIQUE,
    parent     TEXT REFERENCES folders (path) ON UPDATE CASCADE,
    access     JSONB,
    created_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX folders_parent ON folders (parent);

-- Folders used to be mere text on the document. Turn each one, and those
-- above it, into a folder. Nobody has access until an administrator grants it.
INSERT INTO folders (id, path, parent, created_by, created_at)
SELECT gen_random_uuid(),
       '/' || array_to_string(parts[1:depth], '/'),
       CASE WHEN depth > 1 THEN '/' || array_to_string(parts[1:depth - 1], '/') END,
       'upgrade',
       now()
FROM (
    SELECT DISTINCT parts[1:depth] AS parts, depth
    FROM (SELECT DISTINCT string_to_array(substr(folder, 2), '/') AS parts
          FROM documents WHERE folder IS NOT NULL) used,
         generate_series(1, cardinality(parts)) AS depth
) prefixes;

ALTER TABLE documents
    -- Overrides the folder's access list for this document.
    ADD COLUMN access JSONB,
    ADD FOREIGN KEY (folder) REFERENCES folders (path) ON UPDATE CASCADE;

CREATE INDEX documents_folder ON documents (folder);

-- Refiling is an action of its own now. Where the status policy was changed,
-- whoever could edit keeps that right.
UPDATE settings
SET value = (
    SELECT COALESCE(jsonb_object_agg(
        status,
        CASE WHEN actions ? 'edit'
             THEN actions || jsonb_build_object('move', actions -> 'edit')
             ELSE actions END
    ), '{}')
    FROM jsonb_each(value) AS rules (status, actions)
)
WHERE key = 'status_policy';
