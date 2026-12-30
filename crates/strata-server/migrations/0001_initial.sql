-- System of record of the core server.
--
-- Columns hold what the server queries or constrains; JSONB holds values it
-- only ever reads and writes as a whole (metadata maps, ACLs, histories).

-- Runtime-administered policies: status permissions, placement, retention
-- plan. A missing row means the shipped baseline is in force.
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value JSONB NOT NULL
);

-- One row per stored blob. Blobs are written once and never overwritten.
CREATE TABLE blobs (
    id           UUID PRIMARY KEY,
    backend      TEXT NOT NULL,
    location     TEXT NOT NULL,
    encrypted    BOOLEAN NOT NULL,
    size         BIGINT NOT NULL,
    sha256       TEXT NOT NULL,
    content_type TEXT NOT NULL
);

CREATE TABLE documents (
    id                     UUID PRIMARY KEY,
    title                  TEXT NOT NULL,
    owner                  TEXT NOT NULL,
    doc_type               TEXT,
    team                   TEXT,
    keywords               TEXT[] NOT NULL,
    metadata               JSONB NOT NULL,
    folder                 TEXT,
    status                 TEXT NOT NULL,
    classification         TEXT NOT NULL,
    retention              JSONB,
    -- Number of the version in force; NULL until content is uploaded.
    current_version        INTEGER,
    created_at             TIMESTAMPTZ NOT NULL,
    updated_at             TIMESTAMPTZ NOT NULL,
    history                JSONB NOT NULL,
    classification_history JSONB NOT NULL
);

CREATE INDEX documents_status ON documents (status);

-- Every content version of a document (STORE-11). Restoring an old version
-- adds a new row pointing at the same blob.
CREATE TABLE document_versions (
    document      UUID NOT NULL REFERENCES documents ON DELETE CASCADE,
    version       INTEGER NOT NULL,
    blob          UUID NOT NULL REFERENCES blobs,
    comment       TEXT,
    restored_from INTEGER,
    created_by    TEXT NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (document, version)
);

CREATE INDEX document_versions_blob ON document_versions (blob);

ALTER TABLE documents
    ADD FOREIGN KEY (id, current_version) REFERENCES document_versions (document, version);

-- Extracted full text (CAPTURE-07). Goes with its document.
CREATE TABLE document_texts (
    document     UUID PRIMARY KEY REFERENCES documents ON DELETE CASCADE,
    text         TEXT NOT NULL,
    extracted_by TEXT NOT NULL,
    extracted_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE dossiers (
    id         UUID PRIMARY KEY,
    name       TEXT NOT NULL,
    owner      TEXT NOT NULL,
    metadata   JSONB NOT NULL,
    acl        JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

-- References filed into a dossier: a document, or an external record. A
-- destroyed document takes the references to it along.
CREATE TABLE dossier_entries (
    seq       BIGINT GENERATED ALWAYS AS IDENTITY,
    id        UUID PRIMARY KEY,
    dossier   UUID NOT NULL REFERENCES dossiers ON DELETE CASCADE,
    document  UUID REFERENCES documents ON DELETE CASCADE,
    reference JSONB NOT NULL,
    added_by  TEXT NOT NULL,
    added_at  TIMESTAMPTZ NOT NULL,
    note      TEXT,
    access    JSONB,
    UNIQUE (dossier, document)
);

CREATE INDEX dossier_entries_document ON dossier_entries (document);

-- Status-change feed for the workflow engine (WORKFLOW-08). Sequence
-- numbers are assigned under a lock, in commit order.
CREATE TABLE status_events (
    seq         BIGINT PRIMARY KEY,
    document    UUID NOT NULL,
    from_status TEXT NOT NULL,
    to_status   TEXT NOT NULL,
    changed_by  TEXT NOT NULL,
    changed_at  TIMESTAMPTZ NOT NULL
);

-- Deletion history (PRESERVE-08) and expiry notifications (PRESERVE-07).
-- Both outlive the document they are about, hence no foreign keys.
CREATE TABLE deletions (
    seq         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    document    UUID NOT NULL UNIQUE,
    certificate JSONB NOT NULL
);

CREATE TABLE retention_notifications (
    seq          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    document     UUID NOT NULL UNIQUE,
    notification JSONB NOT NULL
);

-- Audit trail (STORE-12).
CREATE TABLE audit_log (
    seq     BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    at      TIMESTAMPTZ NOT NULL,
    actor   TEXT NOT NULL,
    action  TEXT NOT NULL,
    subject UUID,
    details JSONB NOT NULL
);

CREATE INDEX audit_log_subject ON audit_log (subject, seq);

-- Evidence is only ever added. This stops the application and accidents; a
-- database superuser can still get around it (see PRESERVE-02).
CREATE FUNCTION forbid_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION '% is append-only', TG_TABLE_NAME;
END
$$;

CREATE TRIGGER append_only BEFORE UPDATE OR DELETE OR TRUNCATE ON audit_log
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_change();
CREATE TRIGGER append_only BEFORE UPDATE OR DELETE OR TRUNCATE ON deletions
    FOR EACH STATEMENT EXECUTE FUNCTION forbid_change();
