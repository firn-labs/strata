# Flow export format

Implements **WORKFLOW-07** (portability guarantee), building on
**WORKFLOW-06** (one serializable definition behind every representation).
All workflow definitions can leave a Strata installation and come back —
or move to another one — without loss. A DMS that accumulates hundreds of
flows must never become un-replaceable because its logic is trapped inside.

## Envelope

Every export — whether of one flow or all of them — is a single JSON
document with the same shape:

```json
{
  "format": "strata-flows",
  "version": 2,
  "flows": [
    {
      "id": "0b8f8f2e-6a3f-4d9d-9c1e-2f4a9d6b7c8d",
      "name": "Incoming invoices",
      "owner": "accounting",
      "nodes": [
        { "id": "filed", "kind": "trigger",
          "config": { "source": "filed", "folder": "/inbox" } },
        { "id": "big?", "kind": "condition",
          "config": { "field": "meta.amount", "operator": "greater_than", "value": 1000 } },
        { "id": "ask", "kind": "approval",
          "config": { "assignees": [{ "group": "accounting" }] } },
        { "id": "file", "kind": "step", "config": { "action": "move", "folder": "/invoices" } }
      ],
      "edges": [
        { "from": "filed", "to": "big?" },
        { "from": "big?", "to": "ask", "branch": "true" },
        { "from": "big?", "to": "file", "branch": "false" },
        { "from": "ask", "to": "file", "branch": "approved" }
      ]
    }
  ]
}
```

- `format` — always `"strata-flows"`. Importers reject anything else.
- `version` — format version, currently `2`. Bumped when older engines could
  not read what is written; an importer accepts the versions it knows and
  rejects the rest with a clear error instead of guessing. Version 2 added
  approvals, notifications, and calls to other systems. Version 1 stays importable.
- `flows` — the flow definitions themselves, **verbatim**. This is the same
  JSON graph structure the visual editor saves and the engine executes
  (WORKFLOW-06); the export adds nothing and strips nothing. What nodes can
  be told to do is described in [workflow-api.md](workflow-api.md).

Flows name the connections they use. Their addresses and secrets are not
part of a flow and are not exported.

Who may use a flow, whose rights it uses, whether it is on, and its earlier
versions belong to the installation and are not exported.

Exports are deterministic: flows are ordered by name, then id, so exporting
the same engine twice yields the same document (diffable, versionable).

## API

| Endpoint | Meaning |
| --- | --- |
| `GET /flows/export` | All flows the caller may see in one envelope; for administrators, all there are |
| `GET /flows/{id}/export` | One flow, same envelope shape |
| `POST /flows/import?on_conflict=fail\|replace\|skip` | Import an envelope; for administrators |

Because single-flow exports use the same envelope, any export is a valid
import payload.

## Import semantics

- **Ids are preserved.** A re-imported flow keeps its id, so references to
  it (run history, links, other systems) stay valid across the round trip.
- **All-or-nothing.** The entire envelope is validated first — format
  marker, version, structural validity of every flow, duplicate ids within
  the payload. A rejected import leaves the engine untouched.
- **Conflicts are explicit.** If an imported id already exists,
  `on_conflict` decides: `fail` (default) rejects the whole import with
  `409 Conflict`, `replace` saves the imported definitions as new versions,
  `skip` keeps the existing ones and imports only the new flows. The response
  reports every flow as `imported`, `replaced`, or `skipped`. Flows that are
  the same already are always skipped.
- **Imported flows are off**, and nobody is responsible for them. Whoever
  switches one on lends it their rights. New flows are visible to
  administrators until they grant access.
- **Flows with unknown settings are imported**, so that nothing is lost, but
  cannot be switched on. `problems` in the response says what to correct, flow
  by flow.

## Round-trip guarantee

Export → import → identical behavior. This is contractual and covered by
tests (`crates/strata-workflow/tests/export_import_api.rs`): a flow
exported from one engine and imported into another produces an identical
export there, and executing the same trigger with the same input yields the
same step trace — same nodes visited, same decisions, same outcomes.
