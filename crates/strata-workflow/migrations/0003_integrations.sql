-- Telling people about their tasks (WORKFLOW-04).
ALTER TABLE tasks
    -- When to tell people next: at once, and again once the task is overdue.
    ADD COLUMN notify_at TIMESTAMPTZ,
    ADD COLUMN notify_attempts INTEGER NOT NULL DEFAULT 0;

UPDATE tasks SET notify_at = now() WHERE closed_at IS NULL;

CREATE INDEX tasks_notify ON tasks (notify_at) WHERE closed_at IS NULL;
