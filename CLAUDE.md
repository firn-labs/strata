# Strata — project conventions

Strata is an open-source (AGPL-3.0-or-later) document management system by Firn Labs.
Three layers: Rust core server (storage + system of record), Rust workflow engine,
SvelteKit frontend. See `docs/architecture.md` before making cross-layer changes.

## Layout

- `crates/strata-common` — types shared across services (wire format lives here)
- `crates/strata-storage` — `StorageProvider` trait + backends; only stores bytes, no metadata logic
- `crates/strata-db` — PostgreSQL connection and migrations, shared by both services
- `crates/strata-server` — core API: documents, metadata, versioning, auth, audit, retention, search
- `crates/strata-workflow` — workflow engine: flow definitions (JSON graphs), execution, logging
- `frontend/` — SvelteKit + Svelte 5 + Tailwind v4 + TypeScript
- `deploy/` — Dockerfiles and compose stack
- `docs/` — architecture and requirements (distilled from the founding thesis + mind maps)

## Architecture rules

- Only `strata-server` talks to storage. The workflow engine and frontend go through its API.
- API-first: every server capability is exposed via API and callable by the workflow
  layer — nothing may be UI-only. Requirements carry stable IDs (`STORE-03`); reference
  them in issues and PRs (see `docs/requirements/README.md`).
- Storage providers implement `StorageProvider` and store *bytes only* — versioning,
  permissions, and metadata belong to the server.
- Documents are addressed by `DocumentId`, never by storage path.
- Durable state lives in PostgreSQL. Each service owns its schema and its `migrations/`;
  released migrations are never edited, only added to.
- Changes and their audit entry are written in one transaction. Blobs are write-once:
  write new blobs before the commit, remove old ones after it.
- Every handler names who may call it through its extractor: `Principal` (signed in),
  `Administrator`, or `Operator` (administrators and services). Access to documents is
  decided in `access.rs` only; what a caller may not view is "not found".
- Flows act through the server on behalf of their responsible person, never with rights
  of their own. Steps may run twice after a crash: look at the document first.
- Requests to addresses that users or administrators entered go through `outbound.rs`,
  which keeps them out of internal networks. Secrets are sealed with the operator key and
  never returned, logged, or sent to the engine.
- Users and groups are referred to by name. Names never change and are never reused.
- Types crossing a service boundary go in `strata-common`.
- Workflow definitions must stay plain serializable data (JSON graphs) — the visual
  editor, textual view, and engine all consume the same structure.

## Checks (run before every push)

```bash
cargo fmt --check
cargo clippy --workspace -- -D warnings
cargo test --workspace        # needs DATABASE_URL, a role that may create databases
cd frontend && npm run lint && npm run check && npm run test:unit -- --run
```

## Git workflow

- Feature branch per issue; branch from `main`.
- PRs land via **"Rebase and merge"** — keep linear history. Resolve conflicts by
  rebasing onto `main` and force-pushing with `--force-with-lease`; never merge `main` in.
- One issue = one PR, even if the issue has multiple phases.

## Frontend conventions

- Every text goes through `i18n.t` and exists in `src/lib/i18n/en.ts` and `de.ts`; the
  type checker reports what is missing.
- API calls live in `src/lib/api.ts`, those to the engine in `src/lib/workflow.ts`. Show errors with `i18n.error(error, {409: …})`,
  naming what a status means in that place.
- Uploaded content is untrusted: never put it into the page as HTML, never open it in
  a frame.
- Colors and control styles are defined in `src/routes/layout.css`.

- Svelte 5 runes. Careful with logging inside `$effect`/`$derived` — reads become
  reactive dependencies; only log `$state` after the first `await`.
- Check the icon registry before adding new SVG icon files.
