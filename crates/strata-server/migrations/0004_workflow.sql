-- What the workflow engine needs to act on documents (WORKFLOW-08).

-- The feed of what happens to documents, beyond changes of status. Sequence
-- numbers are still assigned under a lock, in commit order, so a reader that
-- remembers the last one misses nothing.
ALTER TABLE status_events RENAME TO document_events;
ALTER TABLE document_events RENAME COLUMN changed_by TO caused_by;
ALTER TABLE document_events RENAME COLUMN changed_at TO at;
ALTER TABLE document_events
    ALTER COLUMN from_status DROP NOT NULL,
    ALTER COLUMN to_status DROP NOT NULL,
    ADD COLUMN kind TEXT NOT NULL DEFAULT 'status_changed'
        CHECK (kind IN ('filed', 'status_changed')),
    -- Where the document was, and its type, when it happened.
    ADD COLUMN folder TEXT,
    ADD COLUMN doc_type TEXT,
    -- The workflow run that caused it, if one did.
    ADD COLUMN run UUID;
ALTER TABLE document_events ALTER COLUMN kind DROP DEFAULT;

-- `actor` stays the person whose rights were used. `via` names the service
-- that acted for them, `run` the workflow run this was part of.
ALTER TABLE audit_log
    ADD COLUMN via TEXT,
    ADD COLUMN run UUID;
