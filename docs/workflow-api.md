# Workflow API

Flows do by themselves what people would otherwise do by hand: when a document
is filed, when its status changes, at certain times, or when somebody starts
them. Implements WORKFLOW-01 and WORKFLOW-03 to WORKFLOW-09.

The engine listens below `/workflow/` in the Compose stack and on port 8081
otherwise. Callers sign in as for the server, see [access-api.md](access-api.md).
Errors look the same as there.

## A flow

A graph of nodes and edges. This one asks the accounting group about every
invoice over 1,000 and then moves it:

```json
{
  "name": "Large invoices",
  "owner": "accounting",
  "enabled": true,
  "nodes": [
    { "id": "filed", "kind": "trigger",
      "config": { "source": "filed", "folder": "/inbox", "doc_type": "Invoice" } },
    { "id": "large?", "kind": "condition",
      "config": { "field": "meta.amount", "operator": "greater_than", "value": 1000 } },
    { "id": "ask", "kind": "approval",
      "config": { "assignees": [{ "group": "accounting" }], "instructions": "May we pay this?",
                  "due_days": 3, "escalate_to": [{ "user": "nora" }] } },
    { "id": "file", "kind": "step", "config": { "action": "move", "folder": "/invoices" } },
    { "id": "mark", "kind": "step",
      "config": { "action": "set_metadata", "values": { "rejected": "yes" } } }
  ],
  "edges": [
    { "from": "filed", "to": "large?" },
    { "from": "large?", "to": "ask", "branch": "true" },
    { "from": "large?", "to": "file", "branch": "false" },
    { "from": "ask", "to": "file", "branch": "approved" },
    { "from": "ask", "to": "mark", "branch": "rejected" }
  ]
}
```

Edges from a condition carry the branch `true` or `false`, edges from an approval
`approved` or `rejected`, others none. If several edges fit, they are followed one
after the other, each to its end; an approval on the first holds up the others. A
branch without an edge simply ends. Nothing leads to a trigger, and a circle has to
pass through an approval, so that somebody can end it.

All of this, and every setting below, is checked when a flow is saved. The answer
`422` lists everything that is wrong in `problems`.

### Triggers

| `source` | Settings | Starts a run |
| --- | --- | --- |
| `manual` (default) | | when somebody asks for it |
| `filed` | `folder`, `subfolders` (default `true`), `doc_type` | when a document is created in a folder or moved to one |
| `status_changed` | `from`, `to`, and as above | when the status of a document changes |
| `schedule` | `at`, `time_zone`, `weekdays` or `month_days`, `folder`, `filter` | at that time, on all days unless some are named |

All settings but `at` and `time_zone` are optional.

A schedule follows the clock on the wall: `"at": "07:30", "time_zone": "Europe/Berlin"`
is half past seven in summer and in winter. Where a month has no day 31, its last day
counts. With a `folder` (including those below) or a `filter`
(see [search-api.md](search-api.md)), one run starts for every document that fits, up
to 1,000, but not for those that still have an unfinished run from the same schedule.
Without either, a single run starts that is about no document. If no engine was
running at the time, the schedule fires once when one is back.

**A flow never sets itself off.** Each run remembers which flows led to it. None of
them starts again because of what it does, neither directly nor through other flows.

**A flow does not start for documents its responsible person may not see.** With the
default rules, that includes the drafts of others, even in shared folders. To work with
what colleagues file, wait for `status_changed` to `in_use` instead of `filed`.

If a trigger fits but nothing starts, the flow's `trigger_problem` says why.

### Steps

| `action` | Settings | |
| --- | --- | --- |
| `set_metadata` | `values` | Sets these details and leaves the others alone; `null` removes one. May have gaps, see below |
| `move` | `folder` | |
| `change_status` | `to`, `comment` | |
| `notify` | `to`, `text` | Tells users and groups something, see [access-api.md](access-api.md#notifications) |
| `call` | `connection`, `method`, `path`, `body`, `save` | Calls another system |

`notify` and `call` also work in runs that are not about a document.

**Gaps.** `{{meta.amount}}` in a text stands for a value of the document, with the same
names as in conditions, `{{document}}` for its ID, and `{{input.rate}}` for a value the run
was started with or that an earlier step kept. If it is missing, the run fails rather than
writing or sending something incomplete.

**Calling other systems.** An administrator sets up the connection first, see
[access-api.md](access-api.md#connections-to-other-systems-workflow-09). A flow only names
it, and never contains a secret:

```json
{
  "action": "call",
  "connection": "erp",
  "method": "post",
  "path": "/suppliers/{{meta.supplier}}/check",
  "body": { "amount": "{{meta.amount}}" },
  "save": { "limit": "terms.0.limit" }
}
```

`method` is `get`, `post`, `put`, `patch`, or `delete`. Values in `path` are encoded, so
that they cannot change where the call goes. `body` is sent as JSON. `save` keeps single
values of a JSON answer: here, `{{input.limit}}` in later steps and `"input": "limit"` in
conditions. What is not in the answer is left out; `exists` tells.

Every call carries an `Idempotency-Key`, the same if a step is repeated, so that the other
system can recognize repetitions. Answers with 408, 425, 429, or 5xx are tried again like
any other trouble (see [Runs](#runs)); other errors and redirects end the run.

What a flow sends leaves Strata. Whoever builds a flow can send what the document says to
the systems they may use, so give access to connections accordingly.

### Conditions

`field` looks at the document as it is at that moment: `title`, `owner`, `doc_type`,
`team`, `folder`, `status`, or `meta.<key>`. `input` looks at what the run was started
with. Operators are `equals`, `not_equals`, `greater_than`, `at_least`, `less_than`,
`at_most`, and `exists`.

Numbers are compared exactly as numbers, dates (`2027-01-31`) as dates. If the value is
missing or cannot be compared, the run **fails**: an invoice without an amount must not
pass for a small one. Use `exists` first where that may happen.

### Approvals

`assignees` and `escalate_to` name users and groups: `{"user": "nora"}`,
`{"group": "accounting"}`. Any one of them decides, and the first answer counts. With
`due_days`, the task is overdue after that many days, and `escalate_to` may decide as
well. The people asked need access to the document themselves; a task does not grant it.

## Whose rights a flow uses

Those of one person, the **responsible** one, as they are at the moment of each step,
and never more. Administrators are no exception: for a flow, their rights to documents
are those of anybody else.

Whoever changes what a flow does becomes responsible for it. So being allowed to edit
a flow is no way around the permissions of folders. A new name or other access changes
nothing about that. `PUT /flows/{id}/responsible` takes a flow on as it is.

If that person's account is disabled, runs stop with this reason and triggers start
nothing until somebody else takes the flow on. Runs that have already started keep the
person they started with.

The server's audit trail names the person, and next to them the engine (`via`) and the
run (`run`).

## Managing flows

| Endpoint | | Needs |
| --- | --- | --- |
| `GET /flows` | The flows one may run or edit | |
| `POST /flows` | Create one; also takes `access` and `enabled` (default `false`) | signed in |
| `GET /flows/{id}` | | `run` |
| `PUT /flows/{id}` | Save `name`, `owner`, `nodes`, `edges`, and the `version` they are based on | `edit` |
| `DELETE /flows/{id}` | Delete it and cancel its unfinished runs | `edit` |
| `PUT /flows/{id}/enabled` | `true` or `false` | `edit` |
| `PUT /flows/{id}/access` | `{"run": […], "edit": […]}` with users, groups, or `"anyone"` | `edit` |
| `PUT /flows/{id}/responsible` | Become responsible | `edit` |
| `GET /flows/{id}/versions` | Who saved what when | `run` |
| `GET /flows/{id}/versions/{version}` | The flow as it was | `run` |
| `GET /flows/export`, `GET /flows/{id}/export` | See [flow-export-format.md](flow-export-format.md) | `run` |
| `POST /flows/import` | | administrator |

`edit` includes `run`. Without an access list, only the creator may edit a new flow.
Administrators may edit every flow. A flow one has no access to is "not found".

Every change makes a new version. Runs finish with the version they started with. If
somebody else has saved a version since the one a change is based on, the answer is
`409`.

A flow that is off starts no new runs, not even by hand; those that have started go on.

`owner` names the team a flow belongs to, for orientation only.

## Runs

| Endpoint | | Needs |
| --- | --- | --- |
| `POST /flows/{id}/runs` | Start: `{"trigger": "<node>", "document": "<id>", "input": {…}}` | `run` |
| `GET /flows/{id}/runs` | Newest first; `?status=`, `?limit=` (50, at most 200), `?before=<run>` | `run` |
| `GET /runs/{id}` | One run with its `trace` | `run` |
| `POST /runs/{id}/cancel` | Stop it | `edit` |

Only `manual` triggers can be started by hand, and only for documents the caller may view.
The answer comes at once, with the run as it begins.

A run is `running`, `waiting` for a decision, `completed`, `failed`, or `canceled`. The
trace has every step with its settings, times, and outcome: what was done, which branch a
condition chose, why, and for which value (`actual`), who decided what, or the reason the
server gave for refusing. While it waits, `waiting_for` names those who may decide.

Whoever may not view the document sees which steps were taken, but not the document, the
input, reasons, or comments (`"withheld": true`).

**If something goes wrong.** When the server cannot be reached or is overloaded, the step
is tried again after 10 seconds, then after longer and longer pauses of up to an hour,
twelve times in about six hours. The run stays `running` and shows `attempts`,
`last_error`, and `next_at`. What the server refuses ends the run at once: trying again
would not help.

**Restarts.** Runs are kept in the database and saved after every step. An engine that
stops, even in the middle of a step, loses nothing: another one goes on within about a
minute. Several engines can share the work. A step may then be done twice, which is why
each one looks first whether the document already is as it should be.

## Tasks

| Endpoint | |
| --- | --- |
| `GET /tasks` | What one is asked to decide, the most urgent first |
| `GET /tasks/{id}` | One of these, also when it is closed |
| `POST /tasks/{id}/decision` | `{"decision": "approved", "comment": "…"}` or `"rejected"` |

Only those who are asked can see a task or decide, not even administrators. Whoever comes
second gets `409`. If nobody is left who could decide, an editor of the flow can cancel
the run.

Everybody who is asked gets a [notification](access-api.md#notifications) when a task is
new and when it is overdue; then, those in `escalate_to` get one as well. Trouble with
that never holds up a run.

## Setup

| Variable | |
| --- | --- |
| `DATABASE_URL` | PostgreSQL, the same database as the server's |
| `STRATA_SERVER_URL` | Where the engine reaches the server; default `http://localhost:8080` |
| `STRATA_WORKFLOW_TOKEN` | The same value as the server's. Without it, flows cannot start or do anything |
| `STRATA_WORKFLOW_ADDR` | Default `0.0.0.0:8081` |

## Upgrading from 0.5

- Flows from before did nothing but write a log. They are kept with their runs, but are
  **off** and visible to administrators only. Flows with settings that had no meaning yet
  have to be corrected first; `problems` lists them.
- `POST /flows/{id}/runs` answers before the run is done, and the steps of a run are in
  `trace`; `steps` is their number.
- Run histories are sorted newest first.
