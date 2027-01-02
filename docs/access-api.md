# Accounts, folders, and permissions

Routes are given as the server sees them. In the compose stack they are below
`/api`, e.g. `http://localhost:8000/api/auth/login`.

## First setup

Open Strata in a browser. It asks for a setup code and the first account, and
then leads through the first group and its people, a folder, and document types.
All but the account can be skipped and done later.

The code makes sure that whoever finds a new installation first cannot take it
over. While there is no administrator, the server writes one to its log at every
start, unless the operator chose one with `STRATA_SETUP_CODE`. Once there is an
administrator, no code is accepted any more. Without a browser:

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
| `GET`, `POST /users`, `PATCH /users/{name}` | Accounts: `display_name`, `email`, `password`, `administrator`, `disabled`, `sso_subject`. |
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
changing a document (`GET` and `PATCH /documents/{id}`), changing its status,
searching, notifying people, and calling other systems. If the person has no active account, the answer is `403` with
`"reason": "person_unavailable"`. The audit trail shows the person as `actor`, the
engine as `via`, and the `run`.

**The event feed.** `GET /events?after=<seq>&limit=<n>` tells what happened to
documents, oldest first: `filed` in a folder, or `status_changed`. Each entry has the
document, its folder and type at that time, who did it, and which run caused it, if
one did. `latest` is the number of the newest entry. Administrators can read it as
well. `GET /events/status` has changes of status only, in the shape it always had.

Who may run and edit a flow is decided by the flow's own access list.

## Operations

For administrators only.

| Endpoint | |
| --- | --- |
| `GET /operations` | Version, database, storage, backups, and work in the background |
| `GET /operations/texts` | Documents whose text could not be read: those the caller may view, and how many `others` there are |
| `POST /operations/texts/retry` | Read those that failed again |
| `POST /operations/mails/retry` | Send e-mails again that were given up |

Backups, restoring, and the complete export are commands on the server, see
[operations.md](operations.md). `GET /folders/{id}/export` is for everybody, see
[export-format.md](export-format.md).

## Notifications

| Endpoint | |
| --- | --- |
| `GET /notifications` | One's own, newest first, and how many are `unread`. `?unread=true`, `?limit=` (50, at most 200; 0 for just the number), `?before=<id>` |
| `POST /notifications/read` | `{"id": 5}` marks one, `{"up_to": 5}` that one and all before it |
| `POST /notifications` | Send one; for administrators, Strata services, and steps of flows. The same `key` reaches nobody twice |

They come from flows (`message`), from tasks (`task`, `task_overdue`,
`task_escalated`; see [workflow-api.md](workflow-api.md)), and from the retention plan
(`retention`).

A notification does not open a document. Its title only appears for those who may view
it at that moment; for others, `document` is `null`.

**E-mail.** If the operator configured a mail server (`STRATA_SMTP_…` and
`STRATA_MAIL_FROM`, see `deploy/.env.example`), notifications also go to everybody who
has an `email` in their account. Administrators enter it; with single sign-on it is taken
from the provider if the account has none. An e-mail contains the document's title and a
link, never the text of the notification. It is not sent to those who may not view the
document at that moment, or who have read the notification already. If the mail server
does not work, it is tried again for about two days.

## Connections to other systems (WORKFLOW-09)

Steps of flows can call other systems, but only those an administrator has set up as a
**connection**. Together with its address, a connection keeps the secrets Strata
identifies itself with there.

| Endpoint | | For |
| --- | --- | --- |
| `GET /connections` | Those one's own flows may use: `name` and `url`. Administrators see all of them in full, but never the value of a secret | everybody |
| `PUT /connections/{name}` | Set one up or change it | administrators |
| `DELETE /connections/{name}` | Flows that use it fail from then on | administrators |
| `POST /calls` | Make a call | steps of flows |

```json
{
  "url": "https://erp.example.org/api",
  "access": [{ "group": "accounting" }],
  "private_network": false,
  "secrets": { "Authorization": "Bearer …" }
}
```

- `access` names the users and groups whose flows may use the connection, or `"anyone"`.
- `secrets` are headers sent with every call. Those that are not mentioned stay as they
  are, `null` removes one. If the host, port, or protocol changes, all are removed: a
  secret is only ever sent to the host it was entered for. They are encrypted with the
  operator key and appear in no answer, log, or export.
- `private_network` allows addresses in internal networks and plain `http`. Without it,
  only the public internet can be reached. Mind that Strata's own database and services
  are in an internal network as well.

What a name resolves to is checked when connecting. Link-local addresses and those where
cloud providers hand out credentials are never possible. Redirects are not followed, a
call may take 20 seconds, and an answer may have 1 MB. Proxies from the environment are
not used.

The audit trail has an entry for every call, with connection and method, but without the
path, which may say something about a document.

## Upgrading from 0.2

- Folder names on documents become folders. They are **closed** until an
  administrator sets access lists.
- Documents keep their owner by name: the account must have the same name, and
  names are lower case now.
- The headers `x-strata-user` and `x-strata-groups` no longer have any effect.
