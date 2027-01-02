# Export format

Everything in Strata can be taken out at any time, in files that can be read without
Strata (STORE-06). An export is a ZIP file. There are two kinds:

| | Complete | Of a folder |
| --- | --- | --- |
| How | `strata-server export`, see [operations.md](operations.md) | *More* → *Export folder*, or `GET /folders/{id}/export` |
| By whom | the operator of the server | everybody who may view something in the folder |
| Contains | everything but secrets | the folder and those below, with the documents the caller may view |

Administrators do not automatically see every document, which is why the complete export
is not offered to them in the interface.

An export is for reading and for moving to another system. It is not a backup: Strata
cannot bring an installation back from it. Flows can be imported again.

## What is in it

```text
README.txt                                  this, in short
documents/Invoices/2027/Turbine repair/     one directory per document
    v1.pdf, v2.pdf                          every version
    document.json                           everything known about it
    text.txt                                its text, if there is any
unfiled/Draft/…                             documents outside any folder
documents.json                              list of all documents
folders.json
export.json                                 written last
PROBLEMS.txt                                only if something could not be read
```

Only in the complete export:

| File | |
| --- | --- |
| `folders.json` | With access lists and permitted types; in the export of a folder, just the paths |
| `document-types.json` | See [types-api.md](types-api.md) |
| `users.json`, `groups.json` | Without passwords and sign-in identifiers |
| `dossiers.json` | With references to documents by `id` |
| `policies.json` | `status`, `placement`, and `retention` |
| `connections.json` | Names, hosts, and names of secret headers. No secrets, and no full addresses, because these can contain some |
| `deletions.json` | Certificates of deleted documents |
| `flows.json` | In the [flow export format](flow-export-format.md), ready for import |
| `flow-settings.json` | Who may use them, whose rights they use, whether they are on |
| `audit.jsonl` | The audit trail, one JSON object per line, oldest first |

Runs of flows, notifications, and API tokens are not part of an export.

## The JSON files

UTF-8, times in UTC as in `2027-01-02T14:01:10Z`.

**`export.json`** has `format` (`"strata-export"`), `format_version` (`1`),
`strata_version`, `created_at`, `folder` (`null` for a complete export), the number of
`documents`, and `problems`. It comes last: an export without it is not complete. The
version is raised when programs reading exports would have to change; new fields and files
can appear at any time.

**`documents.json`** is a list of `id`, `title`, `folder`, `doc_type`, and `path`, the
directory in the export.

**`document.json`** has what `GET /documents/{id}` returns, and

- `versions`: a list of `version`, `file` (`null` if the content could not be read), `size`,
  `sha256`, `content_type`, `comment`, `restored_from`, `created_by`, and `created_at`;
- `text`: `file`, `extracted_by`, and whether it was `recognized` in images and may
  therefore have mistakes; `null` if there is none.

## Names

Directories are named after folders and titles, as far as file systems allow it.
Characters that Windows does not permit become `_`; control characters and those that
change the direction of writing are left out; names are cut after 80 characters. If two
names would be the same, also apart from upper and lower case, the second one gets a
` (2)`. No name can lead out of the directory an export is unpacked to. The original names
are in the JSON files.

The ending of a file follows its detected type, not its title. What is not known becomes
`.bin`. Uploaded files are as trustworthy as whoever uploaded them.

## Audit

Each export is recorded as `export.created`. For the export of a folder, reading each
document is recorded as well, as if it had been downloaded by itself.
