# Document types API

A document type says which details belong to a document (CAPTURE-10), and a
folder says which types it takes (STORE-13). Together they make details
mandatory where that matters, and nowhere else.

## Types

| Route | Who | Purpose |
| --- | --- | --- |
| `GET /document-types` | everyone | All types with their fields, by name. |
| `POST /document-types` | administrators | Define a type. |
| `PUT /document-types/{name}` | administrators | Replace a definition. Another `name` renames the type on documents, folders, and in the retention plan. |
| `DELETE /document-types/{name}` | administrators | Remove a type. `409` while documents, folders, or the retention plan use it. |

```json
{
  "name": "Invoice",
  "fields": [
    { "key": "amount", "label": "Amount", "kind": "number", "required": true },
    { "key": "due", "label": "Due", "kind": "date", "required": true },
    { "key": "currency", "label": "Currency", "kind": "choice", "options": ["EUR", "CHF"] }
  ]
}
```

`key` is the key in the document's `metadata` and in filters (`meta.amount`):
up to 50 of `a-z`, `0-9`, and `_`. `label` is what people see. Values are text
in one fixed form, no matter who writes them:

| `kind` | Form |
| --- | --- |
| `text` | anything |
| `number` | `-1234.5` |
| `date` | `2026-12-30` |
| `boolean` | `true` or `false` |
| `choice` | one of `options` |

Metadata may hold other keys as well; the type does not touch them.

## Folders

`PUT /folders/{id}/doc-types`, for those who manage the folder:

| Body | Meaning |
| --- | --- |
| `["Invoice", "Receipt"]` | Only these types. |
| `[]` | Anything, also documents without a type. |
| `null` | As in the folder above. At the top, that is anything. |

The nearest folder that sets something decides alone, as with access lists.
`GET /folders` shows for each folder in `doc_types` what applies there,
`GET /folders/{id}` what it sets itself.

## When the rules apply

- When a document is created, and when its type, metadata, or folder changes.
- When it leaves the status draft.
- Details may be missing in one case only: a draft outside any folder. That is
  the place for things to be sorted out later.
- New rules do not reach back. Documents that do not meet them stay as they are
  until somebody changes one of the above.

A refusal is a `422` that says what to do. `fields` has `missing` or `invalid`
for each key, `doc_types` the types the folder takes:

```json
{ "error": "…", "fields": { "amount": "missing", "due": "invalid" } }
{ "error": "…", "doc_types": ["Invoice", "Receipt"] }
```
