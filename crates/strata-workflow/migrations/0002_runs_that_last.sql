-- Flows with versions and rights, runs that survive a restart, triggers, and
-- tasks for people (WORKFLOW-01, WORKFLOW-03, WORKFLOW-04, WORKFLOW-08).

-- Definitions are kept in every version, because a run finishes with the one
-- it started with.
CREATE TABLE flow_versions (
    flow        UUID NOT NULL REFERENCES flows,
    version     INTEGER NOT NULL,
    definition  JSONB NOT NULL,
    -- Whose rights the flow uses. NULL: nobody has taken it on yet.
    responsible TEXT,
    saved_by    TEXT NOT NULL,
    saved_at    TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (flow, version)
);

INSERT INTO flow_versions (flow, version, definition, saved_by, saved_at)
SELECT id, 1, definition, 'upgrade', now() FROM flows;

-- Flows from before did nothing when they ran. They must not start acting on
-- documents just because of an upgrade: they are off, and up to administrators.
ALTER TABLE flows
    DROP COLUMN definition,
    ADD COLUMN version INTEGER NOT NULL DEFAULT 1,
    ADD COLUMN enabled BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN access JSONB NOT NULL DEFAULT '{}',
    -- Why a trigger last did not start anything.
    ADD COLUMN trigger_problem TEXT,
    ADD COLUMN trigger_problem_at TIMESTAMPTZ,
    -- Deleted flows stay for the sake of their runs.
    ADD COLUMN deleted_at TIMESTAMPTZ;
ALTER TABLE flows ALTER COLUMN version DROP DEFAULT;

ALTER TABLE runs
    ADD COLUMN version INTEGER,
    ADD COLUMN responsible TEXT,
    ADD COLUMN triggered_by TEXT,
    ADD COLUMN trigger_node TEXT,
    ADD COLUMN document UUID,
    ADD COLUMN input JSONB,
    ADD COLUMN error TEXT,
    ADD COLUMN started_at TIMESTAMPTZ,
    ADD COLUMN finished_at TIMESTAMPTZ,
    -- Nodes still to visit, the next one last.
    ADD COLUMN pending TEXT[] NOT NULL DEFAULT '{}',
    ADD COLUMN steps INTEGER NOT NULL DEFAULT 0,
    -- The flows this run goes back to: its own, and those whose runs
    -- triggered it. None of them starts again because of it.
    ADD COLUMN chain UUID[] NOT NULL DEFAULT '{}',
    -- Attempts at the next node that failed for reasons that may pass.
    ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN last_error TEXT,
    ADD COLUMN next_at TIMESTAMPTZ,
    -- Whoever holds the lease works on the run, until the lease runs out.
    ADD COLUMN lease UUID,
    ADD COLUMN leased_until TIMESTAMPTZ;

CREATE TABLE run_steps (
    run         UUID NOT NULL REFERENCES runs,
    seq         INTEGER NOT NULL,
    node        TEXT NOT NULL,
    kind        TEXT NOT NULL,
    -- As it was for this run, so that the log makes sense by itself.
    config      JSONB NOT NULL,
    outcome     JSONB NOT NULL,
    started_at  TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (run, seq)
);

UPDATE runs SET
    version = 1,
    triggered_by = record ->> 'triggered_by',
    trigger_node = record ->> 'trigger_node',
    input = record -> 'input',
    error = record ->> 'error',
    started_at = (record ->> 'started_at')::timestamptz,
    finished_at = (record ->> 'finished_at')::timestamptz,
    steps = jsonb_array_length(record -> 'steps'),
    chain = ARRAY[flow];

INSERT INTO run_steps (run, seq, node, kind, config, outcome, started_at, finished_at)
SELECT r.id, (s ->> 'seq')::integer, s ->> 'node', s ->> 'kind', s -> 'config', s -> 'outcome',
       (s ->> 'started_at')::timestamptz, (s ->> 'finished_at')::timestamptz
FROM runs r, jsonb_array_elements(r.record -> 'steps') AS s;

ALTER TABLE runs
    DROP COLUMN record,
    ALTER COLUMN version SET NOT NULL,
    ALTER COLUMN trigger_node SET NOT NULL,
    ALTER COLUMN input SET NOT NULL,
    ALTER COLUMN started_at SET NOT NULL,
    ADD FOREIGN KEY (flow, version) REFERENCES flow_versions,
    ADD CHECK (status IN ('running', 'waiting', 'completed', 'failed', 'canceled'));

CREATE INDEX runs_due ON runs (next_at) WHERE status = 'running';

-- What people are asked to decide.
CREATE TABLE tasks (
    id           UUID PRIMARY KEY,
    run          UUID NOT NULL REFERENCES runs,
    flow         UUID NOT NULL REFERENCES flows,
    node         TEXT NOT NULL,
    document     UUID,
    instructions TEXT NOT NULL,
    assignees    JSONB NOT NULL,
    -- May decide as well once the task is overdue.
    escalate_to  JSONB NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL,
    due_at       TIMESTAMPTZ,
    decision     TEXT CHECK (decision IN ('approved', 'rejected')),
    decided_by   TEXT,
    decided_at   TIMESTAMPTZ,
    comment      TEXT,
    -- Decided, or no longer of interest because the run was canceled.
    closed_at    TIMESTAMPTZ
);

CREATE UNIQUE INDEX tasks_open ON tasks (run) WHERE closed_at IS NULL;

-- How far the server's event feed has been read. `seq` NULL: not at all.
CREATE TABLE feed (
    single BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (single),
    seq    BIGINT
);
INSERT INTO feed DEFAULT VALUES;

-- When the schedule triggers of flows that are on fire next.
CREATE TABLE schedules (
    flow    UUID NOT NULL REFERENCES flows,
    node    TEXT NOT NULL,
    next_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (flow, node)
);
