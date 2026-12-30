# Content, versions, and audit trail

## Content and versions (STORE-11)

Uploading never overwrites. Every upload becomes the document's next version;
earlier ones stay available until the document itself is destroyed.

| Route | Purpose |
| --- | --- |
| `PUT /documents/{id}/content?comment=…` | Store the raw request body as the next version. The comment is optional. |
| `GET /documents/{id}/content` | Content of the version in force. |
| `GET /documents/{id}/versions` | Version history, oldest first. |
| `GET /documents/{id}/versions/{n}/content` | Content of any version. |
| `POST /documents/{id}/versions/{n}/restore` | Bring version `n` back as the newest one (`{"comment": "…"}`, optional). |

Uploading and restoring require `edit` permission, reading requires `view`.

- **Size.** Uploads and downloads are streamed. The limit is 1 GiB, or whatever
  `STRATA_MAX_UPLOAD_MB` says; more is refused with `413`.
- **Type.** Detected from the first bytes; the `Content-Type` header of the
  upload is used where they do not settle it.
- **Checksum.** The SHA-256 of the content is recorded and checked on every
  read. A download of damaged content breaks off instead of completing.
- **Reclassification** applies to all versions: each is moved or encrypted as
  the new tier demands. An upload that overlaps with one is refused with `409`.
- **Downloads** are always sent as attachments. Uploaded files are untrusted
  and must not run in the browser as part of Strata.

Changes to descriptive fields do not create versions; the audit trail records
their old and new values.

## Audit trail (STORE-12)

`GET /documents/{id}/audit?after=<seq>&limit=<n>` lists who did what, oldest
first, up to 1000 entries at a time. It requires `view_audit`, which the shipped
policy grants to the owner and the managers of the folder.

| Classification | Changes | Content downloads | Viewing the record or its text |
| --- | --- | --- | --- |
| `public` | recorded | – | – |
| `internal` | recorded | recorded | – |
| `confidential` and above | recorded | recorded | recorded |

Sign-ins and changes to accounts, folders, access lists, policies, the retention
plan, and dossiers are recorded as well. Administrators read the whole trail at
`GET /audit`.

Appearing in a list or a search result is not recorded.

An entry is written together with the change it describes: neither exists
without the other. The database refuses to change or delete entries. That stops
the application and accidents, not somebody with full access to the database;
tamper evidence is PRESERVE-02.
