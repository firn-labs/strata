# Search API

The search facade (SEARCH-01 … SEARCH-05): one permission-filtered query
core behind every search mode, all exposed on one surface. A document the
caller may not view is invisible to every mode — searching never reveals
more than `GET /documents` would.

## Where the text comes from (CAPTURE-07)

The server reads the text of uploaded files by itself, in the background and
usually within seconds: PDF with a text layer, Word, Excel, PowerPoint and
OpenDocument files, HTML, and plain text. It does not recognize text in
images; scans need a workflow step that does (planned for 0.6).

`GET /documents/{id}` tells in `text` what became of it, and so does the filter
`text:<outcome>`:

| `text` | Meaning |
| --- | --- |
| `null` | There is no file. |
| `pending` | Not read yet. |
| `stored` | The text can be searched. |
| `empty` | The file has no text, for example because it is a scan. |
| `unsupported` | There is no reader for this format. |
| `failed` | The file is damaged, protected, or took too long. The server's log has the reason. |

| Route | Purpose |
| --- | --- |
| `PUT /documents/{id}/text` | Store or replace the text (`{"text": "…"}`), for example from text recognition. Requires edit permission. It stays until the next version of the file. |
| `GET /documents/{id}/text` | The stored text with `extracted_by` / `extracted_at`. The server signs as `text-extraction`. |

Extracted text lies in the database as it is, also for documents whose content
is encrypted on the storage backend. Protect the database and its backups
accordingly.

PDFs are read by `pdftotext` (package `poppler-utils`), a separate process
without access to the server's secrets. The container image includes it. Where
it is missing, PDFs end up as `failed` and everything else works.

Fields (CAPTURE-08) live on the document: `keywords` (list), `metadata`
(see [types-api.md](types-api.md)), and `folder`.

## `GET /search` — the unified endpoint (SEARCH-01/02/05)

All parameters combine freely in one request:

| Parameter | Meaning |
| --- | --- |
| `text` | Words to look for, see below. At most 20. |
| `filter` | Boolean filter string, see grammar below. |
| `folder` | Restrict to this folder and everything below it. |
| `created_after` / `created_before` | Registration-time range (RFC 3339). |
| `limit` | How many hits to return: 50 unless given, at most 200. `total` still reports all matches. |
| `offset` | How many hits to skip, for the pages after the first. |

Every word must occur in the text, title, type, keywords, or metadata:

- as entered, also inside longer words: `vertrag` finds "Mietvertrag";
- in another form of the word, German or English: `vertrag` finds "Verträge";
- `"in quotes"` only exactly as entered, also several words in a row.

Filler words ("the", "und") are ignored next to others, and words of one or two
characters only count as whole words. On their own, both find words that begin
like them.

Hits with the words in the title come first, then those that mention them most.
The order by mentions covers the first 1,000 matches; without `text`, the newest
come first. Each hit carries the document's stable `reference`, descriptive
fields, and, where the text matched, a `snippet` around the first match.

### Filter grammar (SEARCH-02)

```
type:invoice AND (team:finance OR keyword:urgent) NOT status:draft
```

- Terms are `field:value`; values with spaces are quoted
  (`title:"annual report"`), with `\"` and `\\` for quotes and backslashes
  inside. Matching is case-insensitive equality.
- `>`, `>=`, `<`, and `<=` compare numbers and dates: `meta.amount:>=100`,
  `created:<2026-01-01`. Documents whose value is neither never match.
- Operators, loosest binding first: `OR`, `AND` (also implied between
  adjacent terms), `NOT`; parentheses group. Keywords are case-insensitive.
- Fields: `title`, `type`, `team`, `owner`, `status`, `classification`,
  `keyword`, `folder`, `created` and `updated` (days, in UTC), `text` (see
  above), and `meta.<key>` for the metadata map. An unknown
  field is a `400`, not an empty result.
- The same expression exists as plain serializable data
  (`strata_common::FilterExpr`), so workflow steps can build filters as
  JSON instead of concatenating strings.

## Navigation queries (SEARCH-03)

| Route | Purpose |
| --- | --- |
| `GET /search/folders?under=/a/b` | One level of the folder tree: immediate subfolders with viewable-subtree document counts, plus documents filed directly in `under`. Omit `under` for the root. |
| `GET /search/timeline?granularity=year\|month\|day` | Histogram of matches by registration time (UTC buckets, oldest first). Accepts the same `text`/`filter`/`folder`/time-range parameters as `/search`. |

## Stable references (SEARCH-04)

Every document is addressable as `strata:doc:<uuid>` — the identity is the
ID, so references survive renames, refilings, and storage moves.

| Route | Purpose |
| --- | --- |
| `GET /refs/{reference}` | Resolve a reference to its document. Unviewable resolves as `404`, exactly like `GET /documents/{id}`. |

## Speed (ACCESS-12)

Target: with 100,000 documents, the first page of a search for words that occur
in up to a few percent of them appears within half a second.

Measured with 100,000 documents of 400 words each (German word list, 1.2 GB in
the search table) on 4 cores with default PostgreSQL settings, server time
including permissions, for somebody who may see everything:

| Search | Matches | Time |
| --- | --- | --- |
| A rare word (`mietvertrag`) | 468 | 40 ms |
| Two words (`schiff hafen`) | 202 | 60 ms |
| A common word (`sicherheit`) | 5,102 | 330 ms |
| A word in most documents (`rechnung`) | 84,116 | 1.1 s |
| Another form of a word in most documents (`verträge`) | 85,587 | 1.8 s |
| No words, all documents | 100,000 | 120 ms |

A folder, type, or date next to the words makes frequent ones faster. Short
letter groups that are part of many different words are the slow case.
