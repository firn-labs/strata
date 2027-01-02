This is an export from Strata, a document management system.
Everything in it can be read without Strata.

documents/        The folders, as they were in Strata. Each document has a
                  directory of its own, named after its title:
                    v1.pdf, v2.pdf ...   every version, the newest one last
                    document.json        title, type, details, status, history
                    text.txt             its text, as far as it could be read
unfiled/          The same for documents outside any folder.
documents.json    A list of all documents, and where they are in here.
export.json       When and by which version this was made, and whether
                  anything is missing. Without this file, the export is not
                  complete.
PROBLEMS.txt      Only there if content could not be read.

Names were changed where they are not possible as a file name. The original
ones are in the .json files.

The export of a whole installation also has:
folders.json, document-types.json, users.json, groups.json, dossiers.json,
policies.json, connections.json, deletions.json
flows.json        The flows, in the format that Strata can import.
flow-settings.json  Who may use them, and which of them are on.
audit.jsonl       Who did what, one entry per line.

Times are in UTC. The files are described in docs/export-format.md of
https://github.com/firn-labs/strata
