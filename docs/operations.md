# Operating Strata

For whoever runs an installation. The commands are for the Compose stack, from the
repository root. To keep them short, set once per shell:

```bash
export COMPOSE_FILE=deploy/docker-compose.yml
```

In PowerShell: `$env:COMPOSE_FILE = "deploy/docker-compose.yml"`.

## What has to be kept

| | Where | Part of a backup |
| --- | --- | --- |
| Database: documents, versions, people, permissions, types, flows, audit trail | volume `database` | yes |
| Stored files | volume `strata-data` | yes |
| `STRATA_OPERATOR_KEY` | `deploy/.env` | **no** |
| The rest of `deploy/.env`, and the Strata version | | no |

**Keep a copy of the operator key outside the machine, and not next to the backups.**
Confidential files and the secrets of connections are encrypted with it. Without the
key they are lost, backup or not; with it, whoever has a backup can read everything.
The key is therefore never put into a backup. `backup` reminds you of it.

Backups contain everything else in readable form, including files that are not
confidential. Protect them as you protect Strata itself.

## Backup

```bash
docker compose exec server strata-server backup
```

Strata keeps running meanwhile. The backup holds the database as of one moment and
exactly the files that belong to it. Every file is checked while it is copied. If one is
damaged or missing in the storage already, the backup is made anyway, names the document,
and the command fails, so that it does not go unnoticed.

Backups are in the volume `backups`. That does not help if the disk fails, or after
`docker compose down -v`, which deletes all volumes. So either have them written to another
disk by setting `STRATA_BACKUPS` in `deploy/.env` to a directory there that belongs to user
10001, or copy them away:

```bash
docker compose cp server:/var/backups/strata/strata-20270102T013000Z .
```

**Every day.** Set `STRATA_BACKUP_AT=02:30` in `deploy/.env`, and `STRATA_TIME_ZONE`, and
restart with `docker compose up -d`. The newest 14 are kept, or as many as
`STRATA_BACKUP_KEEP` says. Only backups the schedule made for this installation are ever
deleted, and only once a newer one has succeeded; those made by hand stay until you delete
them. A backup that was missed because the machine was off is made after the start. How the
last one went is on the page *Operations*.

Files that have not changed since the last backup are not stored again, if the file system
supports hard links. Each backup is complete nevertheless, and any of them can be deleted.

**Deleted documents** are still in older backups, until these are deleted as well. If you
have to erase something for good, for example on request of a person, keep that in mind when
choosing how many to keep.

## Checking a backup

```bash
docker compose exec server strata-server backups
docker compose exec server strata-server verify latest
```

`verify` reads everything and compares it with the checksums. These are in a common format,
so `sha256sum -c SHA256SUMS` in the directory of a backup does the same without Strata.

A backup you have never restored is only a hope. Try it from time to time, on another
machine or under another project name (`docker compose -p strata-test …`).

## Restore

Into a new, empty installation, for example on a new machine. `deploy/.env` needs the same
`STRATA_OPERATOR_KEY`; everything else may differ. The version of Strata has to be the one
that made the backup, or a newer one.

```bash
docker compose build
docker compose create
docker compose cp strata-20270102T013000Z server:/var/backups/strata/   # unless it is there
docker compose run --rm server restore strata-20270102T013000Z
docker compose up -d
```

`latest` stands for the newest one. The whole backup is checked before anything is changed. The
command refuses a backup that is damaged, needs another operator key, or was made by a newer
version.

To go back to a backup in an installation that is in use, stop the services first and say
so. **This deletes everything that was added since.** Make another backup before, if you can.

```bash
docker compose stop proxy frontend workflow server
docker compose run --rm server backup
docker compose run --rm server restore strata-20270102T013000Z --replace
docker compose up -d
```

If a restore is interrupted, the installation is as it was before. Just start it again.

Afterwards:

- Everybody has to sign in again. Passwords are those of the time of the backup. API tokens
  that were revoked since are valid again; revoke them once more.
- Documents that were deleted since are back.
- Flows go on from where they were. A message or a call to another system that already went
  out may go out a second time.

## Without Compose

The same commands work wherever `strata-server` runs, with the same environment as the
server. They need `pg_dump`, `pg_restore`, and `psql`, at least as new as the database, and
the database user has to own the schemas.

| Variable | |
| --- | --- |
| `STRATA_BACKUP_DIR` | Where backups go; default `./data/backups` |
| `STRATA_BACKUP_AT` | Time of the daily backup, such as `02:30`. Without it, there is none |
| `STRATA_BACKUP_KEEP` | How many of these to keep; default 14 |
| `STRATA_TIME_ZONE` | For that time, such as `Europe/Berlin`; default UTC |

## What a backup looks like

A directory with

- `manifest.json`: when it was made, by which version, how much is in it, and a fingerprint
  that tells which operator key belongs to it;
- `database.dump`: both services' schemas in the custom format of `pg_dump`;
- `blobs/<storage>/…`: the stored files, encrypted where they are encrypted in the storage;
- `SHA256SUMS`: checksums of all of these.
