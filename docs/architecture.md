# Strata architecture

Strata implements the classic ECM lifecycle — **Capture → Store → Access → Workflow →
Search → Deliver → Preserve** — as three independently deployable layers. The founding
requirements come from a bachelor thesis on customizable document management; the
structured requirements catalog distilled from it lives in `docs/requirements/`.

That research validates this exact shape: its core finding is that an
organization-wide DMS needs *functional segmentation* into user interface, logic
(expressed entirely as workflows), and storage management, connected only through
APIs. One rule follows and binds all server work: **every core capability must be
exposed via API and callable by the workflow layer — nothing may be UI-only.**

## The three layers

### 1. Core server (`strata-server`) — "Speicherverwaltung" and system of record

The only component with access to storage media. Responsibilities:

- **Storage abstraction** (`strata-storage`): the `StorageProvider` trait hides the
  medium. Local filesystem (covers host-mounted NFS/SMB) exists; S3-compatible object
  storage and native SMB are planned. Admins configure providers at runtime; an
  ILM/media-migration strategy can later distribute documents across providers.
- **Documents & metadata**: IDs, custom metadata fields (per department, user-defined),
  document classes, E-Akte groupings (a document may appear in several files).
- **Versioning & history**: every upload creates a version attributed to user + time;
  access and change logging with classification-dependent depth
  (see [content-api.md](content-api.md)).
- **AuthN/AuthZ**: built-in accounts, optionally single sign-on (OIDC) through an
  identity provider that can require MFA; permissions by user/group on folders,
  narrowed by document status, and granular rights within an E-Akte
  (see [access-api.md](access-api.md)).
- **Retention & preservation (Preserve)**: deletion deadlines per document type or
  department, deletion evidence (Löschnachweis), tamper-evident audit trail, long-term
  format conversion hooks.
- **Search**: full-text (OCR-fed), filters, categories, boolean queries — exposed as an
  API the frontend builds visual search experiences on.

### 2. Workflow engine (`strata-workflow`) — the routing brain

Departments automate document handling without code:

- Flows are **JSON graph definitions** (trigger / step / condition / approval nodes +
  edges) — see [workflow-api.md](workflow-api.md) and `crates/strata-workflow/src/flow.rs`. The same structure powers the graphical,
  textual, and semantic representations.
- The **visual editor lives in the frontend** (Svelte Flow); this service stores,
  validates, versions, exports, and executes definitions.
- Every execution is **logged step-by-step** (Protokollierung während der Ausführung).
- Runs are kept in the database and saved after every step, so they go on after a
  restart and can wait for people for weeks.
- Flow permissions: who may edit and run each flow. A flow itself acts with the rights
  of the person responsible for it.
- Steps call the core server's API for everything they do. That includes requests to
  other systems: the server makes them, to addresses an administrator allowed.

### 3. Frontend (`frontend/`) — "Benutzeroberfläche"

SvelteKit + Svelte 5 + Tailwind v4. It runs in the browser and talks to the same
API as everybody else, below the same address. Uploaded files are untrusted: the
interface shows PDF (drawn by pdf.js), images, and text itself and offers
everything else as a download; a content security policy keeps foreign code out.

Flows are built here as a diagram (Svelte Flow) or as a list, with the same settings
next to both; either way it is the definition the engine runs. Who is asked for an
approval finds it under "Your tasks", with the document beside the decision.

Two headline capabilities to come:

- **Interface builder**: teams compose their own views (dashboards, capture forms,
  E-Akte layouts) from prebuilt blocks without coding — with an escape hatch to real
  code. Candidate foundation: GrapesJS; decision pending a prototype.
- **Document viewer/editor**: embedded via the **WOPI protocol** so Collabora Online
  or ONLYOFFICE render and edit office formats; annotations overlay the document
  without altering the stored original; PDF tooling via Stirling PDF.

## Durable state

Metadata, flows, runs, and the audit trail live in PostgreSQL; content lives on the
storage backends. Both services share a database but not tables: each has its own
schema and migrations. Where a request changes both, new blobs are written before
the commit and old ones removed after it. A crash in between can leave an unused
blob behind, but never a document without its content. Destroying a document is the
exception: its bytes go first, so a deletion certificate is never wrong.

## Deployment

Everything ships as containers (`deploy/`): `strata-server`, `strata-workflow`,
`frontend` (SvelteKit node adapter), plus optional `collabora` and `stirling-pdf`
sidecars. A desktop companion app may come later; the server is the product.

## Decisions log

| # | Decision | Why |
|---|---|---|
| 1 | Monorepo | Tightly coupled APIs at this stage; split later if needed |
| 2 | Rust for both backend services | One toolchain, shared types via `strata-common`, performance |
| 3 | AGPL-3.0-or-later | Server product; network copyleft keeps hosted forks open |
| 4 | SvelteKit frontend | Team expertise, Svelte Flow available, light runtime |
| 5 | WOPI for office documents | Battle-tested (Nextcloud model); avoids building an editor |
| 6 | API-first: every server capability callable by the workflow layer | Logic lives in workflows (founding research); UI-only features would break that model |
| 7 | PostgreSQL for metadata, flows and full-text search | Concurrent writers, built-in German and English stemming, one database for both services |
| 8 | Built-in accounts, with OIDC single sign-on as an option | Many self-hosters run no identity provider; organizations expect one |
| 9 | The nearest access list decides alone; lists do not add up | One look answers who has access. Adding rights up the tree needs exceptions, and those need explaining |
| 10 | Administrators do not automatically see documents | Running a system is not a reason to read everybody's files; giving oneself access leaves a trace |
| 11 | The server owns accounts and sessions, the engine asks it | Signing out or being disabled works everywhere at once, without shared secrets or tokens that outlive it |
| 12 | The browser calls the API directly, nothing is rendered on the frontend's server | One place that handles sign-in and permissions; the frontend never holds anybody's credentials |
| 13 | PDFs are drawn by pdf.js instead of the browser's own viewer | Works the same everywhere, phones included, and does not run scripts inside the file |
| 14 | Mandatory details come from the type, and folders say which types they take | Rules sit where people file. A draft outside any folder may stay incomplete, so nobody has to invent values |
| 15 | PostgreSQL's own indexes for search, kept up to date by triggers | No second system to run and to keep in step; fast enough for 100,000 documents (see [search-api.md](search-api.md)) |
| 16 | The server reads text from files itself; recognizing text in scans is a workflow step | Search works without setting anything up. Recognition is slow, needs choices, and not everybody needs it. *The second half was replaced by 21* |
| 17 | A flow acts with the current rights of one person: whoever last changed what it does | With rights of its own, editing a flow would be a way around folder permissions. The server checks each step, so lost rights count at once |
| 18 | Runs are rows in PostgreSQL, claimed with a lease and saved after every step | No message broker to run. A step may happen twice after a crash, so steps check first whether there is anything left to do |
| 19 | The engine reads the server's event feed at its own pace | The server works without the engine, and nothing is lost while the engine is down. The price is a delay of a second or two |
| 20 | No flow starts again because of its own doing | Stops endless loops by rule instead of by a limit that is hit after the damage |
| 21 | The server recognizes text in scans as well, in a second queue after the quick one | A scan should be found without anybody building a flow first, and content never has to leave the server for it. Tesseract sits behind a small interface and can be replaced |
| 22 | The server calls other systems for flows; the engine only asks for it | Secrets and the key they are encrypted with stay in one service, and so do the checks of where a call may go |
| 23 | Allowed hosts and secrets are one thing, a connection | A secret cannot be sent to the wrong host if there is no way to say so |
| 24 | E-mails have a title and a link, nothing else | They leave our control; whoever may no longer see a document should not find it in their mailbox |
| 25 | Flows arrange themselves; definitions hold no positions | Nobody tidies up boxes, a flow looks the same to everybody, and imported ones need nothing extra |
| 26 | The list is a full editor, not a fallback | Diagrams are hard to use by keyboard, by screen reader, and on a phone. Both show the same steps, so neither can lag behind |
| 27 | The editor points out mistakes itself, the engine has the last word | People see what is missing while they work, in their language; only the engine's checks count |
| 28 | Setting up needs a code from the server's log or configuration | Otherwise a new installation belongs to whoever opens it first |
| 29 | `strata-server` makes the backups, with PostgreSQL's own tools | Only it knows which files belong to which moment of the database. What others would piece together from two tools does not fit together |
| 30 | A backup never contains the operator key, and says so | Together they would open everything; an operator who thinks the key is in there would find out too late |
| 31 | Backups are directories whose files are shared by hard links | A backup every night costs little, each one is complete, and ordinary tools can check and copy it |
| 32 | Restoring replaces the database in one transaction, after everything was checked | It either works or changes nothing |
| 33 | The complete export is a command on the server, not a button | Follows from 10: being an administrator must not be a way to every document |
| 34 | The export reads the engine's schema through one view that is made for it | The export works while the engine is down, and the engine stays free to change its tables |
| 35 | The server watches retention deadlines, but only tells people | Nobody should lose documents because time passed. Automatic deletion takes a deliberate call |
