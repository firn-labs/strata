# Strata

**An open-source document management system that adapts to you — not the other way around.**

Strata is a highly customizable, self-hosted DMS built as three cleanly separated layers: a fast Rust core that abstracts *where* documents live, a visual workflow engine that lets every department decide *how* documents move, and a frontend with a built-in interface builder that lets teams shape *what* they see — all without writing code, and with full code access when they want it.

> ⚠️ **Status: early.** Filing, versions, accounts, folder permissions, document types, full-text search, and flows with approvals work in the browser, in English and German. The interface builder does not exist yet. See the [roadmap](docs/roadmap.md).

## Architecture

```mermaid
flowchart LR
    subgraph Frontend["Frontend · SvelteKit"]
        UI[Custom interfaces<br/>interface builder]
        FE[Flow editor]
        DV[Document viewer/editor]
    end
    subgraph Workflow["Workflow engine · strata-workflow"]
        WF[Flow definitions<br/>execution + logging]
    end
    subgraph Core["Core server · strata-server"]
        API[REST API<br/>auth · metadata · versioning<br/>search · retention · audit]
        ST[Storage abstraction]
    end
    S3[(S3)]
    FS[(Local / NFS / SMB)]

    UI --> WF
    FE --> WF
    DV --> API
    WF --> API
    API --> ST
    ST --> S3
    ST --> FS
```

| Layer | Directory | Responsibility |
|---|---|---|
| **Core server** | `crates/strata-server` | System of record: documents, metadata, versioning, permissions, audit, retention, search. Only layer that touches storage. |
| **Storage abstraction** | `crates/strata-storage` | `StorageProvider` trait with pluggable backends (local FS today; S3, SMB planned). |
| **Workflow engine** | `crates/strata-workflow` | Stores and executes user-defined flows (JSON graphs) with per-execution logging. |
| **Database access** | `crates/strata-db` | PostgreSQL connection and migrations for both services. |
| **Shared types** | `crates/strata-common` | Types that cross service boundaries. |
| **Frontend** | `frontend/` | SvelteKit app: visual flow editor, no-code interface builder, document viewer. |

Planned integrations: **Collabora Online / ONLYOFFICE** (document viewing & editing via WOPI) and **Stirling PDF** (PDF manipulation as workflow steps) — both as optional containers.

## Development

Prerequisites: Rust (stable), Node.js ≥ 22, PostgreSQL ≥ 16 with its client programs (`pg_dump`, `pg_restore`, `psql`), which make the backups, and `pdftotext` for searching in PDFs (`poppler-utils` on Debian and Ubuntu, `poppler` on Homebrew). Without these, the server works except for that, and some tests fail.

Both services share one database, each in its own schema, and create their tables on start. For development, a throwaway database will do:

```bash
docker run -d --name strata-db -p 127.0.0.1:5432:5432 \
  -e POSTGRES_USER=strata -e POSTGRES_PASSWORD=strata postgres:18

export DATABASE_URL=postgres://strata:strata@localhost/strata
export STRATA_OPERATOR_KEY=$(openssl rand -hex 32)   # keep it: the database remembers which key it belongs to

# Core server (http://localhost:8080/healthz)
cargo run -p strata-server

# Workflow engine (http://localhost:8081/healthz)
cargo run -p strata-workflow

# Frontend (http://localhost:5173, passes /api on to the server)
cd frontend && npm install && npm run dev
```

Before pushing (the tests need `DATABASE_URL`; each one gets a database of its own):

```bash
cargo fmt --check && cargo clippy --workspace -- -D warnings && cargo test --workspace
cd frontend && npm run lint && npm run check && npm run test:unit -- --run
```

## Trying it with Docker

```bash
cp deploy/.env.example deploy/.env    # then fill it in
docker compose -f deploy/docker-compose.yml up --build
```

Strata is then at http://localhost:8000: the server under `/api/`, the workflow engine under `/workflow/`. Open it: it leads through the first setup. The code it asks for is in the server's log (`docker compose -f deploy/docker-compose.yml logs server | grep "Setup code"`).

The stack listens on this machine only. To make it available to others, put a reverse proxy with HTTPS in front and set `STRATA_PUBLIC_URL`; passwords must not travel over plain HTTP.

Backups, upgrades, and exports are described in [docs/operations.md](docs/operations.md). Without `STRATA_OPERATOR_KEY`, encrypted content cannot be read, backup or not: keep a copy outside the machine.

## License

[AGPL-3.0-or-later](LICENSE) — Strata is and stays open source, including when offered as a hosted service.

---

A [Firn Labs](https://github.com/firn-labs) project.
