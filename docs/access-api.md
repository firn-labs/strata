# Accounts, folders, and permissions

Routes are given as the server sees them. In the compose stack they are below
`/api`, e.g. `http://localhost:8000/api/auth/login`.

## First setup

While there is no administrator, the server writes a setup code to its log at
every start. The interface asks for it; without a browser:

```bash
docker compose -f deploy/docker-compose.yml logs server | grep "Setup code"

curl -c cookies http://localhost:8000/api/setup \
  -H 'Content-Type: application/json' \
  -d '{"code": "…", "name": "nora", "password": "at least 12 characters"}'
```

This creates the first administrator and signs them in; it works once. There
are no default passwords.

An administrator who forgot their password gets a new one from the machine
Strata runs on:

```bash
docker compose -f deploy/docker-compose.yml exec server strata-server reset-password nora
```

## Signing in (ACCESS-11)

| Route | Purpose |
| --- | --- |
| `GET /auth/options` | Whether setup is still required, whether single sign-on is offered, and `max_upload_bytes`. Needs no sign-in. |
| `POST /auth/login` | `{"name", "password"}`; answers with a session cookie. |
| `POST /auth/logout` | End the session. |
| `GET /auth/me` | Name, groups, and whether the caller is an administrator. |
| `POST /auth/password` | `{"current", "new"}`; ends all other sessions and removes all API tokens. |
| `GET`, `POST /auth/tokens`, `DELETE /auth/tokens/{id}` | API tokens for scripts: `{"label", "valid_days"}`. The token is shown once. |
| `GET /auth/sso` | Sign in through the identity provider. |

Browsers use the session cookie, everything else sends
`Authorization: Bearer <token>`. The workflow engine accepts both as well; it
asks the server who the caller is.

- **Sessions** end after 7 days without use and after 30 days at the latest,
  those from single sign-on after 12 hours.
- **API tokens** act as the user who created them, for up to 365 days. They
  cannot create further tokens or change the password.
- **Guessing.** After five wrong passwords in a row, a name is blocked for a
  minute after every further attempt.
- **Storage.** Passwords are stored as salted Argon2id hashes, tokens as SHA-256
  hashes.
- **Other websites** cannot make changes with a user's cookie: such requests are
  refused with `403`.

Built-in accounts have no second factor. Where one is needed, connect an
identity provider that asks for it.

## Users and groups

For administrators:

| Route | Purpose |
| --- | --- |
| `GET`, `POST /users`, `PATCH /users/{name}` | Accounts: `display_name`, `password`, `administrator`, `disabled`, `sso_subject`. |
| `GET`, `POST /groups`, `DELETE /groups/{name}` | Groups. One that still has rights somewhere cannot be deleted. |
| `PUT`, `DELETE /groups/{name}/members/{user}` | Members. |
| `GET /audit?after=&limit=&actor=&action=` | The audit trail of the whole installation. |

Everybody signed in can read `GET /directory`: the names of users and groups,
for choosing whom to give access.

User names are permanent, because documents, access lists, and the audit trail
refer to them. Accounts are disabled, not deleted; that takes effect at once.
`PUT /documents/{id}/owner` hands a document to somebody else, for the drafts
of people who left.

Administrators manage accounts, policies, and every folder. They do **not**
automatically see documents. They can give themselves access, which the audit
trail records.

## Folders (ACCESS-09)

| Route | Purpose |
| --- | --- |
| `GET /folders` | All folders the caller has access to, with their `level`, and the folders leading there. |
| `POST /folders` | `{"path": "/sales/offers", "access": …}`. The folder above must exist; top-level folders are up to administrators. |
| `GET /folders/{id}` | The folder with its access list. Requires `manage`. |
| `PATCH /folders/{id}` | `{"path": "…"}` renames or moves it with everything in it. |
| `DELETE /folders/{id}` | Delete it, if it is empty. |
| `PUT /folders/{id}/doc-types` | Which types of documents it takes, see [types-api.md](types-api.md). Requires `manage`. |
| `PUT /folders/{id}/access` | Set its access list; `null` returns to the rules of the folder above. |
| `PUT /documents/{id}/access` | The same for a single document. |

An access list names who may do what:

```json
{
  "view": ["anyone"],
  "edit": [{ "group": "sales" }],
  "manage": [{ "user": "nora" }]
}
```

- `view`: see the folder and read its documents.
- `edit`: also file and change documents, and create subfolders.
- `manage`: also decide who has access, and rename, move, or delete the folder.

**The nearest list decides alone.** A document's own list comes first, then
that of its folder, then the folders above. Lists do not add up: to know who has
access, one list is enough. A top-level folder without a list is closed.

A document outside any folder belongs to its owner until they share it.

## How folder and status work together (ACCESS-10)

The folder grants, the status can only narrow. `GET /policy/status` shows which
actions each status allows and to whom: `anyone` (the folder admits), the
`owner`, the `manager`s of the folder, or named users and groups. As shipped:

| Status | View | Edit | Refile, change status, classify |
| --- | --- | --- | --- |
| Draft | owner | owner | owner |
| In use | anyone | anyone | owner, managers |
| Archived | anyone | nobody | status, deadline and classification: owner, managers |
| Deletable | owner, managers | nobody | like archived; may also delete |

Everything but viewing also requires `edit` in the folder. Refiling a document
requires `edit` in the new folder too; from then on the new folder's rules
apply, and a list of the document's own is dropped.

What a caller may not view is reported as not found. For the rest,
`GET /documents/{id}` lists under `permitted` what the caller may do with the
document right now, and under `manageable` whether they may set its access list.

`GET /documents?folder=/sales/offers` lists the documents filed directly in a
folder, `GET /documents?unfiled=true` those outside any.

## Single sign-on

Strata supports any OpenID Connect provider with the authorization code flow.
Register Strata there as a confidential client with this redirect address:

```text
https://<your address>/api/auth/sso/callback
```

| Setting | Meaning |
| --- | --- |
| `STRATA_PUBLIC_URL` | The address users open, e.g. `https://dms.example.org`. With `https`, cookies are marked as secure. |
| `STRATA_SSO_ISSUER` | The provider's issuer, exactly as in its discovery document, including a trailing slash if there is one. |
| `STRATA_SSO_CLIENT_ID`, `STRATA_SSO_CLIENT_SECRET` | From the registration. |
| `STRATA_SSO_SCOPES` | Requested besides `openid`. Default: `profile email`. |
| `STRATA_SSO_GROUPS_CLAIM` | The ID token claim that lists groups. Default: `groups`. |
| `STRATA_SSO_CREATE_ACCOUNTS` | `false`: only people an administrator has created an account for may sign in. Default: `true`. |

- **Keycloak:** the issuer is `https://<host>/realms/<realm>`. For groups, add a
  *Group Membership* mapper with the claim name `groups` to the client, in the ID
  token, and turn *Full group path* off.
- **Authentik:** the issuer is `https://<host>/application/o/<application>/`. The
  `profile` scope contains the groups.

**Accounts.** The first sign-in creates an account named after
`preferred_username`. If that name is taken, the sign-in is refused, so that
nobody takes over an account by choosing a name. An administrator links an
existing account by setting its `sso_subject` to the user's `sub`; the server's
log names it after a refused attempt.

**Groups** are taken over at each sign-in if a group of the same name exists in
Strata. Others are ignored.

**Failed sign-ins** lead a browser back to the sign-in page, which says that it did
not work. The reason is in the server's log.

**Leavers.** Whoever the provider no longer lets in loses access when the session
ends, after 12 hours at most. API tokens created from such a session last up to
30 days. Disable the account in Strata to lock somebody out at once.

A provider whose certificate comes from a private authority needs that
authority's certificate in the server's container, and `SSL_CERT_FILE` pointing
to a file with all trusted certificates.

## The workflow engine

The engine is known to the server as the user `workflow`, by a token both
services are given as `STRATA_WORKFLOW_TOKEN`. It may read the event feed
and run the retention sweep, but sees documents only where `workflow` has been
granted access, like anybody else.

**On behalf of people.** Flows act with the rights of the person responsible for
them (see [workflow-api.md](workflow-api.md)). The engine names that person in the
header `x-strata-on-behalf-of`, and the run in `x-strata-run`. The server then
applies that person's current rights, without those of an administrator. It accepts
this from the engine's token only, and only for what flows need: reading and
changing a document (`GET` and `PATCH /documents/{id}`), changing its status, and
searching. If the person has no active account, the answer is `403` with
`"reason": "person_unavailable"`. The audit trail shows the person as `actor`, the
engine as `via`, and the `run`.

**The event feed.** `GET /events?after=<seq>&limit=<n>` tells what happened to
documents, oldest first: `filed` in a folder, or `status_changed`. Each entry has the
document, its folder and type at that time, who did it, and which run caused it, if
one did. `latest` is the number of the newest entry. Administrators can read it as
well. `GET /events/status` has changes of status only, in the shape it always had.

Who may run and edit a flow is decided by the flow's own access list.

## Upgrading from 0.2

- Folder names on documents become folders. They are **closed** until an
  administrator sets access lists.
- Documents keep their owner by name: the account must have the same name, and
  names are lower case now.
- The headers `x-strata-user` and `x-strata-groups` no longer have any effect.
