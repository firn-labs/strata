-- Flow definitions and the runs they produced.
--
-- Definitions and traces are kept whole, in the JSON shape the editor saves
-- and the export writes (WORKFLOW-06); columns repeat what is queried.

CREATE TABLE flows (
    id         UUID PRIMARY KEY,
    definition JSONB NOT NULL
);

-- Every executed run with its full step trace (WORKFLOW-05), in execution
-- order.
CREATE TABLE runs (
    seq    BIGINT GENERATED ALWAYS AS IDENTITY,
    id     UUID PRIMARY KEY,
    flow   UUID NOT NULL REFERENCES flows,
    status TEXT NOT NULL,
    record JSONB NOT NULL
);

CREATE INDEX runs_flow ON runs (flow, seq);
