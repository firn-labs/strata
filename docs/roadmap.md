# Roadmap

Where Strata stands, and the order in which it becomes a finished, self-hosted
application. Requirement IDs refer to the [requirements catalog](requirements/README.md).
There are no dates: a version ships when its "done when" line is true.

## Where we start (commit cc94220)

**Solid:** the three-layer split, the domain rules, and the HTTP API design.
Document status, dossiers, retention, classification-driven placement, search,
flow export/import and run traces exist as APIs and are covered by tests.

**Not there yet:** everything that makes it an application.

| V1 area | Exists today | Missing for 1.0 |
|---|---|---|
| Filing and versioning | Document records, content upload/download, local storage, encryption at rest | Metadata is kept in memory and lost on restart. A second upload overwrites the first; there are no versions (STORE-11). Uploads above 2 MB are rejected. No audit trail of accesses (STORE-12). |
| Free metadata | Free key-value text fields, keywords, folder path | User-defined document types with typed and mandatory fields (CAPTURE-10, STORE-13) |
| Search | Full text, boolean filters, folder and timeline queries, stable references | An index (every query scans all documents), automatic text extraction (CAPTURE-07), relevance ranking |
| Permissions | One global policy per document status; ACLs on dossiers | Login (callers name themselves in a header), administrators (any caller can replace the policies), permissions per folder and document (ACCESS-09, ACCESS-11) |
| Workflow builder | Flow storage, validation, conditions, run trace, export/import | Steps are only logged and do nothing (WORKFLOW-08); no automatic triggers, no waiting for people, no permissions, no editor |
| User interface | Empty SvelteKit project | Everything |
| Deployment | Dockerfiles and a compose file | The server's storage path does not point at the mounted volume; no setup, upgrade or backup path |

## Up to 1.0

### 0.2 — Data that stays

Implemented; issues #17, #24, #25, #26, #29 and most of #20 and #21. Comparing
versions and mandatory comments follow with document types (0.5).

- Durable metadata in PostgreSQL, with schema migrations, for both services.
  This includes the parts that get no UI in 1.0 (dossiers, retention, classification).
- Versions: each upload creates one, with user, time and comment; list, download, restore (STORE-11).
- Streaming uploads with a configurable size limit.
- Append-only audit trail for accesses and changes (STORE-12).
- Compose stack that keeps its data (OPS-01).

**Done when** a restart and a container rebuild lose nothing, and an overwritten document can be restored.

### 0.3 — Login and permissions

Implemented; see [access-api.md](access-api.md). Issues #18, #19 and the rest of
#21. Permissions on flows follow in 0.6.

- Real authentication replaces the identity headers: built-in accounts, plus optional single sign-on via OIDC (ACCESS-11).
- Administrator role; policy endpoints restricted to it.
- Folders become objects of their own. Permissions are granted to users and groups on folders and inherited; a document can override them, and its status can only narrow them (ACCESS-09, ACCESS-10).
- The workflow engine gets its own service identity.

**Done when** two teams share one installation without seeing each other's folders.

### 0.4 — First usable interface

Implemented. The interface to retention deadlines, API tokens and the audit trail
is still missing; the API has them.

- Sign-in, folder tree, drag-and-drop filing (CAPTURE-01), document page with metadata and version history.
- Preview for PDF, images and text; everything else downloads (ACCESS-01, in part).
- Administration of users, groups and folder permissions.

**Done when** everyday filing works without touching the API. First version worth using personally.

### 0.5 — Metadata and search

Implemented; see [types-api.md](types-api.md) and [search-api.md](search-api.md).
Saved searches and synonyms are not part of it.

- Document types with typed fields, defined in the UI; few mandatory fields, enforced at filing (CAPTURE-10, STORE-13).
- Text extraction from digital documents, run by a built-in worker (CAPTURE-07, in part).
- Indexed full-text search and one search page combining text, filters, folders and time (SEARCH-01 to SEARCH-05).

**Done when** a document is found by its content and by its fields, within the performance target set here (ACCESS-12).

### 0.6 — Workflow builder

Implemented; see [workflow-api.md](workflow-api.md), and [search-api.md](search-api.md)
for scans. Deputy rules are not part of it; overdue tasks can be escalated. Calls whose
body is more than names with texts can be imported, but not edited in the interface.

- Steps act through the server API: set metadata, move, change status, notify, call HTTP (WORKFLOW-08, WORKFLOW-09).
- Triggers: document filed, status changed, schedule.
- Durable runs that can wait for a person: task list and approval step (WORKFLOW-04).
- Permissions per flow (WORKFLOW-03) and a visual editor (WORKFLOW-01).
- OCR for scans (CAPTURE-05).

**Done when** "invoice filed, over a limit, ask for approval, then move" is built in the UI and survives a restart mid-approval.

### 0.7 — Safe to operate

- Guided first setup (OPS-02).
- Backup and restore that cover the database and the stored files as one consistent
  state, with a check of every backup (STORE-08).
- An upgrade path: what to do before and after, and no older version on a newer
  database (OPS-03).
- Full export of documents, metadata and flows in an open format (STORE-06).
- A page for administrators that shows how the installation is doing, including the
  documents whose text could not be read (CAPTURE-07, #37).
- The server looks for expired retention deadlines by itself and tells those responsible.
  It never deletes anything that way (PRESERVE-07, #50).

Implemented; see [operations.md](operations.md) and [export-format.md](export-format.md).

**Done when** a destroyed installation comes back from its backup with everything in it,
and an installation of 0.5 is upgraded without loss.

### 0.8 — Ready to be handed over

- What the workflow builder still lacks:
  - steps that classify, file into a dossier, and set a retention deadline, and a choice
    whether a run goes on after a step failed (WORKFLOW-08, #23);
  - deputies: whoever is away names somebody who decides in their place (WORKFLOW-04, #51);
  - flows that ship with Strata, and Stirling PDF as a worked example of a connection
    (WORKFLOW-09, WORKFLOW-10, #53).
- Accessibility review, with a screen reader for the way from signing in to filing, and
  automated checks in CI (ACCESS-04, #49).
- Security review.
- Published container images.
- User and operator documentation (OPS-07).

**Done when** the reviews leave nothing serious open, and nobody has to build Strata to run it.

### 1.0 — Ready for other people

Nothing new, only what the test by other people brings up.

**Done when** someone else installs it from the documentation alone, and upgrades it once.

## After 1.0

| Version | Topic | Main requirements |
|---|---|---|
| 1.1 | Office integration: open, edit and save as a new version | ACCESS-07, ACCESS-08 |
| 1.2 | Interface builder: teams assemble their own forms and views | WORKFLOW-02 |
| 1.3 | Dossier UI and e-mail filing | STORE-09, STORE-10, CAPTURE-02 |
| 1.4 | Archiving: retention UI, tamper evidence, long-term formats | PRESERVE-01 to PRESERVE-09, STORE-07 |
| 1.5 | External sharing | DELIVER-03 to DELIVER-06 |

0.7 and 0.8 split up what used to be one step to 1.0.
Only 1.1 is fixed as the next step after 1.0. The order below it is a proposal.
S3 storage (STORE-02) can be added at any point after 0.2.

## Assumptions to confirm

- **Already built, no UI in 1.0:** dossiers, retention and classification stay available through the API.
- **Interface builder after 1.0:** the catalog rates it `must`, but it needs a stable interface to build on.
