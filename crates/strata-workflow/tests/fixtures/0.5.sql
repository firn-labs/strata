-- An installation of version 0.5 with a bit of everything in it, as pg_dump wrote it down.
-- Passwords and tokens were removed. For tests/upgrade.rs.
SET statement_timeout = 0;
SET lock_timeout = 0;
SET idle_in_transaction_session_timeout = 0;
SET transaction_timeout = 0;
SET client_encoding = 'UTF8';
SET standard_conforming_strings = on;
SELECT pg_catalog.set_config('search_path', '', false);
SET check_function_bodies = false;
SET xmloption = content;
SET client_min_messages = warning;
SET row_security = off;
CREATE SCHEMA strata_server;
CREATE SCHEMA strata_workflow;
CREATE EXTENSION IF NOT EXISTS pg_trgm WITH SCHEMA strata_server;
COMMENT ON EXTENSION pg_trgm IS 'text similarity measurement and index searching based on trigrams';
CREATE FUNCTION strata_server.forbid_change() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    RAISE EXCEPTION '% is append-only', TG_TABLE_NAME;
END
$$;
CREATE FUNCTION strata_server.index_changed_document() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    PERFORM index_document(NEW.id);
    RETURN NULL;
END
$$;
CREATE FUNCTION strata_server.index_changed_text() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    PERFORM index_document(CASE WHEN TG_OP = 'DELETE' THEN OLD.document ELSE NEW.document END);
    RETURN NULL;
END
$$;
CREATE FUNCTION strata_server.index_document(id uuid) RETURNS void
    LANGUAGE sql
    AS $$
    INSERT INTO document_search (document, content, words)
    SELECT document,
           title || ' ' || labels || ' ' || body,
           -- A tsvector holds at most 1 MB; the end of very long texts is
           -- only found by its exact spelling.
           setweight(search_words(title), 'A') || setweight(search_words(labels), 'B')
               || setweight(search_words(left(body, 150000)), 'D')
    FROM (
        SELECT d.id AS document,
               search_form(d.title) AS title,
               search_form(concat_ws(' ', d.doc_type, array_to_string(d.keywords, ' '),
                   (SELECT string_agg(value, ' ') FROM jsonb_each_text(d.metadata)))) AS labels,
               search_form(COALESCE(t.text, '')) AS body
        FROM documents d LEFT JOIN document_texts t ON t.document = d.id
        WHERE d.id = index_document.id
    ) parts
    ON CONFLICT (document) DO UPDATE SET content = EXCLUDED.content, words = EXCLUDED.words
$$;
CREATE FUNCTION strata_server.search_form(value text) RETURNS text
    LANGUAGE sql IMMUTABLE PARALLEL SAFE
    AS $$
    SELECT regexp_replace(lower(normalize(value, NFC)), '\s+', ' ', 'g')
$$;
CREATE FUNCTION strata_server.search_words(value text) RETURNS tsvector
    LANGUAGE sql IMMUTABLE PARALLEL SAFE
    AS $$
    SELECT to_tsvector('german', value) || to_tsvector('english', value)
$$;
SET default_tablespace = '';
SET default_table_access_method = heap;
CREATE TABLE strata_server._sqlx_migrations (
    version bigint NOT NULL,
    description text NOT NULL,
    installed_on timestamp with time zone DEFAULT now() NOT NULL,
    success boolean NOT NULL,
    checksum bytea NOT NULL,
    execution_time bigint NOT NULL
);
CREATE TABLE strata_server.audit_log (
    seq bigint NOT NULL,
    at timestamp with time zone NOT NULL,
    actor text NOT NULL,
    action text NOT NULL,
    subject uuid,
    details jsonb NOT NULL
);
ALTER TABLE strata_server.audit_log ALTER COLUMN seq ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME strata_server.audit_log_seq_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);
CREATE TABLE strata_server.blobs (
    id uuid NOT NULL,
    backend text NOT NULL,
    location text NOT NULL,
    encrypted boolean NOT NULL,
    size bigint NOT NULL,
    sha256 text NOT NULL,
    content_type text NOT NULL
);
CREATE TABLE strata_server.deletions (
    seq bigint NOT NULL,
    document uuid NOT NULL,
    certificate jsonb NOT NULL
);
ALTER TABLE strata_server.deletions ALTER COLUMN seq ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME strata_server.deletions_seq_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);
CREATE TABLE strata_server.document_search (
    document uuid NOT NULL,
    content text NOT NULL,
    words tsvector NOT NULL
);
CREATE TABLE strata_server.document_texts (
    document uuid NOT NULL,
    text text NOT NULL,
    extracted_by text NOT NULL,
    extracted_at timestamp with time zone NOT NULL
);
CREATE TABLE strata_server.document_types (
    name text NOT NULL,
    fields jsonb NOT NULL,
    created_at timestamp with time zone NOT NULL
);
CREATE TABLE strata_server.document_versions (
    document uuid NOT NULL,
    version integer NOT NULL,
    blob uuid NOT NULL,
    comment text,
    restored_from integer,
    created_by text NOT NULL,
    created_at timestamp with time zone NOT NULL
);
CREATE TABLE strata_server.documents (
    id uuid NOT NULL,
    title text NOT NULL,
    owner text NOT NULL,
    doc_type text,
    team text,
    keywords text[] NOT NULL,
    metadata jsonb NOT NULL,
    folder text,
    status text NOT NULL,
    classification text NOT NULL,
    retention jsonb,
    current_version integer,
    created_at timestamp with time zone NOT NULL,
    updated_at timestamp with time zone NOT NULL,
    history jsonb NOT NULL,
    classification_history jsonb NOT NULL,
    access jsonb
);
CREATE TABLE strata_server.dossier_entries (
    seq bigint NOT NULL,
    id uuid NOT NULL,
    dossier uuid NOT NULL,
    document uuid,
    reference jsonb NOT NULL,
    added_by text NOT NULL,
    added_at timestamp with time zone NOT NULL,
    note text,
    access jsonb
);
ALTER TABLE strata_server.dossier_entries ALTER COLUMN seq ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME strata_server.dossier_entries_seq_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);
CREATE TABLE strata_server.dossiers (
    id uuid NOT NULL,
    name text NOT NULL,
    owner text NOT NULL,
    metadata jsonb NOT NULL,
    acl jsonb NOT NULL,
    created_at timestamp with time zone NOT NULL,
    updated_at timestamp with time zone NOT NULL
);
CREATE TABLE strata_server.folders (
    id uuid NOT NULL,
    path text NOT NULL,
    parent text,
    access jsonb,
    created_by text NOT NULL,
    created_at timestamp with time zone NOT NULL,
    doc_types text[]
);
CREATE TABLE strata_server.group_members (
    group_name text NOT NULL,
    user_name text NOT NULL,
    from_sso boolean NOT NULL
);
CREATE TABLE strata_server.groups (
    name text NOT NULL,
    created_at timestamp with time zone NOT NULL
);
CREATE TABLE strata_server.login_attempts (
    name text NOT NULL,
    failures integer NOT NULL,
    last_attempt_at timestamp with time zone NOT NULL,
    blocked_until timestamp with time zone
);
CREATE TABLE strata_server.retention_notifications (
    seq bigint NOT NULL,
    document uuid NOT NULL,
    notification jsonb NOT NULL
);
ALTER TABLE strata_server.retention_notifications ALTER COLUMN seq ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME strata_server.retention_notifications_seq_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);
CREATE TABLE strata_server.settings (
    key text NOT NULL,
    value jsonb NOT NULL
);
CREATE TABLE strata_server.status_events (
    seq bigint NOT NULL,
    document uuid NOT NULL,
    from_status text NOT NULL,
    to_status text NOT NULL,
    changed_by text NOT NULL,
    changed_at timestamp with time zone NOT NULL
);
CREATE TABLE strata_server.text_extractions (
    document uuid NOT NULL,
    version integer NOT NULL,
    outcome text NOT NULL,
    attempts integer NOT NULL,
    at timestamp with time zone NOT NULL,
    CONSTRAINT text_extractions_outcome_check CHECK ((outcome = ANY (ARRAY['running'::text, 'stored'::text, 'empty'::text, 'unsupported'::text, 'failed'::text])))
);
CREATE TABLE strata_server.tokens (
    id uuid NOT NULL,
    hash bytea NOT NULL,
    user_name text NOT NULL,
    kind text NOT NULL,
    label text,
    via_sso boolean DEFAULT false NOT NULL,
    created_at timestamp with time zone NOT NULL,
    last_used_at timestamp with time zone NOT NULL,
    expires_at timestamp with time zone,
    CONSTRAINT tokens_kind_check CHECK ((kind = ANY (ARRAY['session'::text, 'api'::text, 'service'::text])))
);
CREATE TABLE strata_server.users (
    name text NOT NULL,
    display_name text NOT NULL,
    password_hash text,
    administrator boolean DEFAULT false NOT NULL,
    disabled boolean DEFAULT false NOT NULL,
    service boolean DEFAULT false NOT NULL,
    sso_issuer text,
    sso_subject text,
    created_at timestamp with time zone NOT NULL
);
CREATE TABLE strata_workflow._sqlx_migrations (
    version bigint NOT NULL,
    description text NOT NULL,
    installed_on timestamp with time zone DEFAULT now() NOT NULL,
    success boolean NOT NULL,
    checksum bytea NOT NULL,
    execution_time bigint NOT NULL
);
CREATE TABLE strata_workflow.flows (
    id uuid NOT NULL,
    definition jsonb NOT NULL
);
CREATE TABLE strata_workflow.runs (
    seq bigint NOT NULL,
    id uuid NOT NULL,
    flow uuid NOT NULL,
    status text NOT NULL,
    record jsonb NOT NULL
);
ALTER TABLE strata_workflow.runs ALTER COLUMN seq ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME strata_workflow.runs_seq_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);
INSERT INTO strata_server._sqlx_migrations VALUES (1, 'initial', '2027-01-02 14:34:53.311146+00', true, '\x67c4d93f4f74c15fe208be63c22770b1274b6f36f5629ad2d9dd2fc601d8554491d1780ee914db327fb4195cfb5ceeeb', 12232839);
INSERT INTO strata_server._sqlx_migrations VALUES (2, 'accounts and folders', '2027-01-02 14:34:53.325921+00', true, '\xcebe009193318c2fc79ce4df090ecbc21edc9afbc0701d3b7966d1e22d43a3c7da3e769916dd27bb9b716e37b15004c9', 8921097);
INSERT INTO strata_server._sqlx_migrations VALUES (3, 'types and search', '2027-01-02 14:34:53.337492+00', true, '\x81a05112288a5f7b3513c763af75bf2f40bdad508c49d4aab841886b6ea32c123b51ee5613acc57f30bde5a397ebb151', 11878693);
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (1, '2027-01-02 14:35:07.52931+00', 'admin', 'setup.completed', NULL, '{"user": "admin"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (2, '2027-01-02 14:35:07.530703+00', 'admin', 'session.started', NULL, '{"sso": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (3, '2027-01-02 14:35:09.600178+00', 'admin', 'user.created', NULL, '{"user": "erika", "administrator": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (4, '2027-01-02 14:35:11.683343+00', 'admin', 'user.created', NULL, '{"user": "nora", "administrator": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (5, '2027-01-02 14:35:13.744793+00', 'admin', 'user.created', NULL, '{"user": "jonas", "administrator": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (6, '2027-01-02 14:35:15.783144+00', 'admin', 'group.created', NULL, '{"group": "Buchhaltung"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (7, '2027-01-02 14:35:17.835244+00', 'admin', 'group.member_added', NULL, '{"user": "nora", "group": "Buchhaltung"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (8, '2027-01-02 14:35:19.908882+00', 'erika', 'session.started', NULL, '{"sso": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (9, '2027-01-02 14:35:21.950211+00', 'nora', 'session.started', NULL, '{"sso": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (10, '2027-01-02 14:35:23.994571+00', 'jonas', 'session.started', NULL, '{"sso": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (11, '2027-01-02 14:35:26.027616+00', 'admin', 'doc_type.created', NULL, '{"name": "Rechnung", "fields": [{"key": "amount", "kind": "number", "label": "Betrag", "required": true}, {"key": "due", "kind": "date", "label": "Fällig am", "required": false}]}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (12, '2027-01-02 14:35:28.05486+00', 'admin', 'folder.created', 'f37e74f8-53d4-4a0c-abe9-a53a39e6f92b', '{"path": "/Eingang", "access": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (13, '2027-01-02 14:35:30.099945+00', 'admin', 'folder.access_set', 'f37e74f8-53d4-4a0c-abe9-a53a39e6f92b', '{"to": {"edit": [{"user": "jonas"}], "view": [{"group": "Buchhaltung"}], "manage": [{"user": "erika"}]}, "from": null, "path": "/Eingang"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (14, '2027-01-02 14:35:32.133491+00', 'admin', 'folder.created', 'a340db82-aecb-4443-88f8-a6cf0ee1270b', '{"path": "/Rechnungen", "access": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (15, '2027-01-02 14:35:34.164566+00', 'admin', 'folder.access_set', 'a340db82-aecb-4443-88f8-a6cf0ee1270b', '{"to": {"edit": [{"user": "jonas"}], "view": [{"group": "Buchhaltung"}], "manage": [{"user": "erika"}]}, "from": null, "path": "/Rechnungen"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (16, '2027-01-02 14:35:36.213542+00', 'admin', 'folder.created', '807790f3-9f65-4e7e-9299-e1181bd1aad9', '{"path": "/Rechnungen/2027", "access": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (17, '2027-01-02 14:35:38.277778+00', 'admin', 'folder.created', 'b89e67f6-0ee4-4601-889e-75638d8faa90', '{"path": "/Verträge", "access": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (18, '2027-01-02 14:35:40.336813+00', 'admin', 'folder.access_set', 'b89e67f6-0ee4-4601-889e-75638d8faa90', '{"to": {"edit": [{"user": "jonas"}], "view": [{"group": "Buchhaltung"}], "manage": [{"user": "erika"}]}, "from": null, "path": "/Verträge"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (19, '2027-01-02 14:35:42.383776+00', 'erika', 'document.created', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"title": "Wartung Turbine", "classification": "internal"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (20, '2027-01-02 14:35:44.481188+00', 'erika', 'version.created', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"size": 19, "sha256": "0697af69b2ac543565d6ec9ec42bdd516b47c56286202c8e1c70c6f2c7d1ea77", "comment": "Stand", "version": 1, "restored_from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (21, '2027-01-02 14:35:44.490556+00', 'text-extraction', 'text.stored', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"characters": 19}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (22, '2027-01-02 14:35:46.538667+00', 'erika', 'version.created', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"size": 31, "sha256": "8392fe08c322309c08a69ca884b8578a199237abecd125f4cf2d28a44b23208d", "comment": "Stand", "version": 2, "restored_from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (23, '2027-01-02 14:35:46.548399+00', 'text-extraction', 'text.stored', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"characters": 31}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (24, '2027-01-02 14:35:48.589093+00', 'erika', 'status.changed', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"at": "2027-01-02T14:35:48.58787Z", "by": "erika", "to": "in_use", "from": "draft"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (25, '2027-01-02 14:35:50.638384+00', 'jonas', 'document.created', '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', '{"title": "Gehaltsliste", "classification": "strictly_confidential"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (26, '2027-01-02 14:35:52.71107+00', 'jonas', 'version.created', '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', '{"size": 22, "sha256": "23d3712eaf14a5398c248060e2e10b066782c39a39c27a99fa32919a2147facb", "comment": "Stand", "version": 1, "restored_from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (27, '2027-01-02 14:35:52.718846+00', 'text-extraction', 'text.stored', '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', '{"characters": 22}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (28, '2027-01-02 14:35:54.747631+00', 'jonas', 'status.changed', '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', '{"at": "2027-01-02T14:35:54.747023Z", "by": "jonas", "to": "in_use", "from": "draft"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (29, '2027-01-02 14:35:56.806998+00', 'erika', 'document.access_set', '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', '{"to": {"edit": [], "view": [], "manage": [{"user": "erika"}]}, "from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (30, '2027-01-02 14:35:58.855902+00', 'nora', 'document.created', '52f0721f-7640-4e1c-9b94-085e522dbc0a', '{"title": "Mein Entwurf", "classification": "internal"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (31, '2027-01-02 14:36:00.916811+00', 'nora', 'version.created', '52f0721f-7640-4e1c-9b94-085e522dbc0a', '{"size": 22, "sha256": "f17c47a44bb38299225b5da58f5af4a4f26df91da90a4bd78707af54a386a0d1", "comment": "Stand", "version": 1, "restored_from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (32, '2027-01-02 14:36:00.92428+00', 'text-extraction', 'text.stored', '52f0721f-7640-4e1c-9b94-085e522dbc0a', '{"characters": 21}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (33, '2027-01-02 14:36:02.955553+00', 'erika', 'document.created', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"title": "Rahmenvertrag", "classification": "confidential"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (34, '2027-01-02 14:36:05.035706+00', 'erika', 'version.created', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"size": 10, "sha256": "c8d287ec61d3c67f2d9b940a11da98159ccb9f684473b157f26d20795d9bb931", "comment": "Stand", "version": 1, "restored_from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (35, '2027-01-02 14:36:05.042947+00', 'text-extraction', 'text.stored', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"characters": 10}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (36, '2027-01-02 14:36:07.103387+00', 'erika', 'version.created', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"size": 10, "sha256": "8315aaf49e77490abb818ff12f12dc7bc406b17ddab2ec7210d1f9de55af4931", "comment": "Stand", "version": 2, "restored_from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (37, '2027-01-02 14:36:07.11081+00', 'text-extraction', 'text.stored', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"characters": 10}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (38, '2027-01-02 14:36:09.142276+00', 'erika', 'status.changed', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"at": "2027-01-02T14:36:09.141824Z", "by": "erika", "to": "in_use", "from": "draft"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (39, '2027-01-02 14:36:11.209099+00', 'erika', 'status.changed', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"at": "2027-01-02T14:36:11.208664Z", "by": "erika", "to": "archived", "from": "in_use"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (40, '2027-01-02 14:36:13.264886+00', 'erika', 'retention.set', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"to": {"set_at": "2027-01-02T14:36:13.264662Z", "set_by": "erika", "source": "explicit", "delete_after": "2030-01-01T00:00:00Z"}, "from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (41, '2027-01-02 14:36:15.32264+00', 'erika', 'document.created', '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', '{"title": "Altes Protokoll", "classification": "internal"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (42, '2027-01-02 14:36:17.385115+00', 'erika', 'version.created', '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', '{"size": 9, "sha256": "ea4b7af99a25c49bb42a6739427ae8e006c3f6c01c787c3a98bb956c8dfe294e", "comment": "Stand", "version": 1, "restored_from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (43, '2027-01-02 14:36:17.392185+00', 'text-extraction', 'text.stored', '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', '{"characters": 9}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (44, '2027-01-02 14:36:19.426996+00', 'erika', 'status.changed', '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', '{"at": "2027-01-02T14:36:19.426549Z", "by": "erika", "to": "in_use", "from": "draft"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (45, '2027-01-02 14:36:21.47511+00', 'erika', 'status.changed', '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', '{"at": "2027-01-02T14:36:21.474705Z", "by": "erika", "to": "archived", "from": "in_use"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (46, '2027-01-02 14:36:23.511535+00', 'erika', 'status.changed', '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', '{"at": "2027-01-02T14:36:23.511305Z", "by": "erika", "to": "deletable", "from": "archived"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (47, '2027-01-02 14:36:25.546366+00', 'erika', 'document.deleted', '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', '{"trigger": "manual", "certificate": "a3d148fd-40e0-4a0b-ace5-2cd39185875a"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (48, '2027-01-02 14:36:27.597975+00', 'erika', 'document.created', '28e1bbc7-0ba4-445b-86ab-c32fd4d92ca9', '{"title": "Ohne Datei", "classification": "internal"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (49, '2027-01-02 14:36:29.654774+00', 'erika', 'document.created', 'bf991027-5a92-4833-b4dc-ca52d6682fe0', '{"title": "Großes Bild", "classification": "internal"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (50, '2027-01-02 14:36:31.747609+00', 'erika', 'version.created', 'bf991027-5a92-4833-b4dc-ca52d6682fe0', '{"size": 3000000, "sha256": "f1108f9b9b99760f4adf29c3db5c99816e2c657f982381801232d2721654b700", "comment": "Stand", "version": 1, "restored_from": null}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (52, '2027-01-02 14:36:33.786039+00', 'erika', 'version.restored', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"size": 19, "sha256": "0697af69b2ac543565d6ec9ec42bdd516b47c56286202c8e1c70c6f2c7d1ea77", "comment": null, "version": 3, "restored_from": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (54, '2027-01-02 14:36:35.826932+00', 'admin', 'setting.replaced', NULL, '{"to": [{"doc_type": "Rechnung", "on_expiry": "notify_responsible", "retain_for_days": 3650}], "from": [], "setting": "retention_plan"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (55, '2027-01-02 14:36:37.87511+00', 'erika', 'dossier.created', 'cf551e07-3c55-4ffc-8a62-e8578ddbd53e', '{"name": "Turbine 7"}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (51, '2027-01-02 14:36:33.647738+00', 'text-extraction', 'text.stored', 'bf991027-5a92-4833-b4dc-ca52d6682fe0', '{"characters": 2601135}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (53, '2027-01-02 14:36:33.793535+00', 'text-extraction', 'text.stored', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"characters": 19}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (56, '2027-01-02 14:37:11.484591+00', 'erika', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (57, '2027-01-02 14:37:13.540163+00', 'erika', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (58, '2027-01-02 14:37:15.600841+00', 'erika', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 3}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (59, '2027-01-02 14:37:21.752074+00', 'erika', 'content.read', '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (60, '2027-01-02 14:37:23.791715+00', 'erika', 'text.read', '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', '{}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (61, '2027-01-02 14:37:27.841372+00', 'erika', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (62, '2027-01-02 14:37:29.888826+00', 'erika', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (63, '2027-01-02 14:37:31.930337+00', 'erika', 'text.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (64, '2027-01-02 14:37:40.078677+00', 'erika', 'content.read', 'bf991027-5a92-4833-b4dc-ca52d6682fe0', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (65, '2027-01-02 14:37:52.386866+00', 'nora', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (66, '2027-01-02 14:37:54.4294+00', 'nora', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (67, '2027-01-02 14:37:56.472819+00', 'nora', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 3}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (68, '2027-01-02 14:38:02.578795+00', 'nora', 'content.read', '52f0721f-7640-4e1c-9b94-085e522dbc0a', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (69, '2027-01-02 14:38:08.710607+00', 'nora', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (70, '2027-01-02 14:38:10.776115+00', 'nora', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (71, '2027-01-02 14:38:12.810843+00', 'nora', 'text.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (72, '2027-01-02 14:38:23.000792+00', 'jonas', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (73, '2027-01-02 14:38:25.046136+00', 'jonas', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (74, '2027-01-02 14:38:27.076907+00', 'jonas', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 3}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (75, '2027-01-02 14:38:33.209711+00', 'jonas', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (76, '2027-01-02 14:38:35.259051+00', 'jonas', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (77, '2027-01-02 14:38:37.298082+00', 'jonas', 'text.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (78, '2027-01-02 14:39:08.108263+00', 'admin', 'session.started', NULL, '{"sso": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (79, '2027-01-02 14:39:10.150189+00', 'erika', 'session.started', NULL, '{"sso": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (80, '2027-01-02 14:39:12.199625+00', 'nora', 'session.started', NULL, '{"sso": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (81, '2027-01-02 14:39:14.255349+00', 'jonas', 'session.started', NULL, '{"sso": false}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (82, '2027-01-02 14:39:16.313824+00', 'erika', 'dossier.entry_added', 'cf551e07-3c55-4ffc-8a62-e8578ddbd53e', '{"entry": "f8054d73-fdb2-4eb5-8159-4510eeab98d7", "reference": {"document": "8512a970-0860-44fc-93a9-462e44ab7e0b"}}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (83, '2027-01-02 14:39:40.789147+00', 'erika', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (84, '2027-01-02 14:39:42.850818+00', 'erika', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (85, '2027-01-02 14:39:44.899134+00', 'erika', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 3}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (86, '2027-01-02 14:39:51.032317+00', 'erika', 'content.read', '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (87, '2027-01-02 14:39:53.09455+00', 'erika', 'text.read', '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', '{}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (88, '2027-01-02 14:39:57.204938+00', 'erika', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (89, '2027-01-02 14:39:59.258309+00', 'erika', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (90, '2027-01-02 14:40:01.312365+00', 'erika', 'text.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (91, '2027-01-02 14:40:09.453561+00', 'erika', 'content.read', 'bf991027-5a92-4833-b4dc-ca52d6682fe0', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (92, '2027-01-02 14:40:21.805258+00', 'nora', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (93, '2027-01-02 14:40:23.85512+00', 'nora', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (94, '2027-01-02 14:40:25.912147+00', 'nora', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 3}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (95, '2027-01-02 14:40:32.044573+00', 'nora', 'content.read', '52f0721f-7640-4e1c-9b94-085e522dbc0a', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (96, '2027-01-02 14:40:38.173137+00', 'nora', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (97, '2027-01-02 14:40:40.209481+00', 'nora', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (98, '2027-01-02 14:40:42.252075+00', 'nora', 'text.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (99, '2027-01-02 14:40:52.524756+00', 'jonas', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (100, '2027-01-02 14:40:54.576383+00', 'jonas', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (101, '2027-01-02 14:40:56.633587+00', 'jonas', 'content.read', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"version": 3}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (102, '2027-01-02 14:41:02.784158+00', 'jonas', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 1}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (103, '2027-01-02 14:41:04.819804+00', 'jonas', 'content.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{"version": 2}');
INSERT INTO strata_server.audit_log OVERRIDING SYSTEM VALUE VALUES (104, '2027-01-02 14:41:06.874748+00', 'jonas', 'text.read', 'b031820b-e3af-49fb-bd6e-722e1064dac2', '{}');
INSERT INTO strata_server.blobs VALUES ('463ab8c2-c7c5-4c61-a892-19e2afaf91e0', 'local', 'internal', false, 19, '0697af69b2ac543565d6ec9ec42bdd516b47c56286202c8e1c70c6f2c7d1ea77', 'text/plain; charset=utf-8');
INSERT INTO strata_server.blobs VALUES ('7d71bfb5-6c1c-4fd6-bd89-0c3e6c7258ab', 'local', 'internal', false, 31, '8392fe08c322309c08a69ca884b8578a199237abecd125f4cf2d28a44b23208d', 'text/plain; charset=utf-8');
INSERT INTO strata_server.blobs VALUES ('523ad23c-f71f-4120-bd87-23efbbb30f11', 'local', 'internal', true, 22, '23d3712eaf14a5398c248060e2e10b066782c39a39c27a99fa32919a2147facb', 'text/plain; charset=utf-8');
INSERT INTO strata_server.blobs VALUES ('8a784d6d-25f3-40b4-ab17-90cdbd30738b', 'local', 'internal', false, 22, 'f17c47a44bb38299225b5da58f5af4a4f26df91da90a4bd78707af54a386a0d1', 'text/plain; charset=utf-8');
INSERT INTO strata_server.blobs VALUES ('a830214a-0bea-4c06-a4ff-026b08fddc2a', 'local', 'internal', true, 10, 'c8d287ec61d3c67f2d9b940a11da98159ccb9f684473b157f26d20795d9bb931', 'text/plain; charset=utf-8');
INSERT INTO strata_server.blobs VALUES ('c47a0024-2d7b-4c14-94e6-9ed6309157b0', 'local', 'internal', true, 10, '8315aaf49e77490abb818ff12f12dc7bc406b17ddab2ec7210d1f9de55af4931', 'text/plain; charset=utf-8');
INSERT INTO strata_server.blobs VALUES ('9d1b5391-32a5-4ff2-b894-7e4ee3ec428e', 'local', 'internal', false, 3000000, 'f1108f9b9b99760f4adf29c3db5c99816e2c657f982381801232d2721654b700', 'text/plain; charset=utf-8');
INSERT INTO strata_server.deletions OVERRIDING SYSTEM VALUE VALUES (1, '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', '{"id": "a3d148fd-40e0-4a0b-ace5-2cd39185875a", "owner": "erika", "title": "Altes Protokoll", "trigger": "manual", "document": "7623f247-2bb1-4988-9b81-cfef1d7cd6ca", "versions": 1, "deleted_at": "2027-01-02T14:36:25.542706Z", "deleted_by": "erika"}');
INSERT INTO strata_server.document_search VALUES ('1c432b47-17e6-405a-952d-7e0f6a5b2ea9', 'gehaltsliste  streng geheime wartung', '''gehaltslist'':1A,2A ''geheim'':4,7 ''streng'':3,6 ''wartung'':5,8');
INSERT INTO strata_server.document_search VALUES ('52f0721f-7640-4e1c-9b94-085e522dbc0a', 'mein entwurf  nur für mich: wartung', '''entwurf'':2A,4A ''für'':10 ''mein'':3A ''mich'':11 ''nur'':9 ''wartung'':8,12');
INSERT INTO strata_server.document_search VALUES ('b031820b-e3af-49fb-bd6e-722e1064dac2', 'rahmenvertrag  vertrag v2', '''rahmenvertrag'':1A,2A ''v2'':4,6 ''vertrag'':3,5');
INSERT INTO strata_server.document_search VALUES ('28e1bbc7-0ba4-445b-86ab-c32fd4d92ca9', 'ohne datei  ', '''datei'':2A,4A ''ohn'':3A');
INSERT INTO strata_server.document_search VALUES ('8512a970-0860-44fc-93a9-462e44ab7e0b', 'wartung turbine rechnung turbine wartung 2027-02-01 1560 wartung der turbine', '''-01'':10B,17B ''-02'':9B,16B ''1560'':11B,18B ''2027'':8B,15B ''der'':23 ''rechnung'':5B,12B ''turbin'':2A,4A,6B,13B,21,24 ''wartung'':1A,3A,7B,14B,19,22');
INSERT INTO strata_server.document_search VALUES ('bf991027-5a92-4833-b4dc-ca52d6682fe0', 'großes bild  ', '''bild'':2A,4A ''gross'':1A ''große'':3A');
INSERT INTO strata_server.document_texts VALUES ('1c432b47-17e6-405a-952d-7e0f6a5b2ea9', 'streng geheime Wartung', 'text-extraction', '2027-01-02 14:35:52.718123+00');
INSERT INTO strata_server.document_texts VALUES ('52f0721f-7640-4e1c-9b94-085e522dbc0a', 'nur für mich: Wartung', 'text-extraction', '2027-01-02 14:36:00.923694+00');
INSERT INTO strata_server.document_texts VALUES ('b031820b-e3af-49fb-bd6e-722e1064dac2', 'Vertrag v2', 'text-extraction', '2027-01-02 14:36:07.110167+00');
INSERT INTO strata_server.document_texts VALUES ('8512a970-0860-44fc-93a9-462e44ab7e0b', 'Wartung der Turbine', 'text-extraction', '2027-01-02 14:36:33.793087+00');
INSERT INTO strata_server.document_types VALUES ('Rechnung', '[{"key": "amount", "kind": "number", "label": "Betrag", "required": true}, {"key": "due", "kind": "date", "label": "Fällig am", "required": false}]', '2027-01-02 14:35:26.026932+00');
INSERT INTO strata_server.document_versions VALUES ('8512a970-0860-44fc-93a9-462e44ab7e0b', 1, '463ab8c2-c7c5-4c61-a892-19e2afaf91e0', 'Stand', NULL, 'erika', '2027-01-02 14:35:44.480375+00');
INSERT INTO strata_server.document_versions VALUES ('8512a970-0860-44fc-93a9-462e44ab7e0b', 2, '7d71bfb5-6c1c-4fd6-bd89-0c3e6c7258ab', 'Stand', NULL, 'erika', '2027-01-02 14:35:46.537945+00');
INSERT INTO strata_server.document_versions VALUES ('1c432b47-17e6-405a-952d-7e0f6a5b2ea9', 1, '523ad23c-f71f-4120-bd87-23efbbb30f11', 'Stand', NULL, 'jonas', '2027-01-02 14:35:52.710671+00');
INSERT INTO strata_server.document_versions VALUES ('52f0721f-7640-4e1c-9b94-085e522dbc0a', 1, '8a784d6d-25f3-40b4-ab17-90cdbd30738b', 'Stand', NULL, 'nora', '2027-01-02 14:36:00.916391+00');
INSERT INTO strata_server.document_versions VALUES ('b031820b-e3af-49fb-bd6e-722e1064dac2', 1, 'a830214a-0bea-4c06-a4ff-026b08fddc2a', 'Stand', NULL, 'erika', '2027-01-02 14:36:05.03532+00');
INSERT INTO strata_server.document_versions VALUES ('b031820b-e3af-49fb-bd6e-722e1064dac2', 2, 'c47a0024-2d7b-4c14-94e6-9ed6309157b0', 'Stand', NULL, 'erika', '2027-01-02 14:36:07.102986+00');
INSERT INTO strata_server.document_versions VALUES ('bf991027-5a92-4833-b4dc-ca52d6682fe0', 1, '9d1b5391-32a5-4ff2-b894-7e4ee3ec428e', 'Stand', NULL, 'erika', '2027-01-02 14:36:31.747173+00');
INSERT INTO strata_server.document_versions VALUES ('8512a970-0860-44fc-93a9-462e44ab7e0b', 3, '463ab8c2-c7c5-4c61-a892-19e2afaf91e0', NULL, 1, 'erika', '2027-01-02 14:36:33.785635+00');
INSERT INTO strata_server.documents VALUES ('1c432b47-17e6-405a-952d-7e0f6a5b2ea9', 'Gehaltsliste', 'jonas', NULL, NULL, '{}', '{}', '/Verträge', 'in_use', 'strictly_confidential', NULL, 1, '2027-01-02 14:35:50.637132+00', '2027-01-02 14:35:56.806741+00', '[{"at": "2027-01-02T14:35:54.747023Z", "by": "jonas", "to": "in_use", "from": "draft"}]', '[]', '{"edit": [], "view": [], "manage": [{"user": "erika"}]}');
INSERT INTO strata_server.documents VALUES ('52f0721f-7640-4e1c-9b94-085e522dbc0a', 'Mein Entwurf', 'nora', NULL, NULL, '{}', '{}', NULL, 'draft', 'internal', NULL, 1, '2027-01-02 14:35:58.855121+00', '2027-01-02 14:36:00.916391+00', '[]', '[]', NULL);
INSERT INTO strata_server.documents VALUES ('b031820b-e3af-49fb-bd6e-722e1064dac2', 'Rahmenvertrag', 'erika', NULL, NULL, '{}', '{}', '/Verträge', 'archived', 'confidential', '{"set_at": "2027-01-02T14:36:13.264662Z", "set_by": "erika", "source": "explicit", "delete_after": "2030-01-01T00:00:00Z"}', 2, '2027-01-02 14:36:02.954615+00', '2027-01-02 14:36:13.264662+00', '[{"at": "2027-01-02T14:36:09.141824Z", "by": "erika", "to": "in_use", "from": "draft"}, {"at": "2027-01-02T14:36:11.208664Z", "by": "erika", "to": "archived", "from": "in_use"}]', '[]', NULL);
INSERT INTO strata_server.documents VALUES ('28e1bbc7-0ba4-445b-86ab-c32fd4d92ca9', 'Ohne Datei', 'erika', NULL, NULL, '{}', '{}', '/Eingang', 'draft', 'internal', NULL, NULL, '2027-01-02 14:36:27.597267+00', '2027-01-02 14:36:27.597267+00', '[]', '[]', NULL);
INSERT INTO strata_server.documents VALUES ('bf991027-5a92-4833-b4dc-ca52d6682fe0', 'Großes Bild', 'erika', NULL, NULL, '{}', '{}', '/Eingang', 'draft', 'internal', NULL, 1, '2027-01-02 14:36:29.653896+00', '2027-01-02 14:36:31.747173+00', '[]', '[]', NULL);
INSERT INTO strata_server.documents VALUES ('8512a970-0860-44fc-93a9-462e44ab7e0b', 'Wartung Turbine', 'erika', 'Rechnung', NULL, '{turbine,wartung}', '{"due": "2027-02-01", "amount": "1560"}', '/Rechnungen/2027', 'in_use', 'internal', NULL, 3, '2027-01-02 14:35:42.380482+00', '2027-01-02 14:36:33.785635+00', '[{"at": "2027-01-02T14:35:48.58787Z", "by": "erika", "to": "in_use", "from": "draft"}]', '[]', NULL);
INSERT INTO strata_server.dossier_entries OVERRIDING SYSTEM VALUE VALUES (1, 'f8054d73-fdb2-4eb5-8159-4510eeab98d7', 'cf551e07-3c55-4ffc-8a62-e8578ddbd53e', '8512a970-0860-44fc-93a9-462e44ab7e0b', '{"document": "8512a970-0860-44fc-93a9-462e44ab7e0b"}', 'erika', '2027-01-02 14:39:16.312801+00', 'Rechnung', NULL);
INSERT INTO strata_server.dossiers VALUES ('cf551e07-3c55-4ffc-8a62-e8578ddbd53e', 'Turbine 7', 'erika', '{"Standort": "Halle 3"}', '{"edit": ["owner"], "view": ["owner"], "manage": ["owner"]}', '2027-01-02 14:36:37.874288+00', '2027-01-02 14:39:16.312801+00');
INSERT INTO strata_server.folders VALUES ('f37e74f8-53d4-4a0c-abe9-a53a39e6f92b', '/Eingang', NULL, '{"edit": [{"user": "jonas"}], "view": [{"group": "Buchhaltung"}], "manage": [{"user": "erika"}]}', 'admin', '2027-01-02 14:35:28.054347+00', NULL);
INSERT INTO strata_server.folders VALUES ('a340db82-aecb-4443-88f8-a6cf0ee1270b', '/Rechnungen', NULL, '{"edit": [{"user": "jonas"}], "view": [{"group": "Buchhaltung"}], "manage": [{"user": "erika"}]}', 'admin', '2027-01-02 14:35:32.133065+00', NULL);
INSERT INTO strata_server.folders VALUES ('807790f3-9f65-4e7e-9299-e1181bd1aad9', '/Rechnungen/2027', '/Rechnungen', NULL, 'admin', '2027-01-02 14:35:36.213286+00', NULL);
INSERT INTO strata_server.folders VALUES ('b89e67f6-0ee4-4601-889e-75638d8faa90', '/Verträge', NULL, '{"edit": [{"user": "jonas"}], "view": [{"group": "Buchhaltung"}], "manage": [{"user": "erika"}]}', 'admin', '2027-01-02 14:35:38.277595+00', NULL);
INSERT INTO strata_server.group_members VALUES ('Buchhaltung', 'nora', false);
INSERT INTO strata_server.groups VALUES ('Buchhaltung', '2027-01-02 14:35:15.78259+00');
INSERT INTO strata_server.settings VALUES ('retention_plan', '[{"doc_type": "Rechnung", "on_expiry": "notify_responsible", "retain_for_days": 3650}]');
INSERT INTO strata_server.settings VALUES ('operator_key_fingerprint', '"example"');
INSERT INTO strata_server.status_events VALUES (1, '8512a970-0860-44fc-93a9-462e44ab7e0b', 'draft', 'in_use', 'erika', '2027-01-02 14:35:48.58787+00');
INSERT INTO strata_server.status_events VALUES (2, '1c432b47-17e6-405a-952d-7e0f6a5b2ea9', 'draft', 'in_use', 'jonas', '2027-01-02 14:35:54.747023+00');
INSERT INTO strata_server.status_events VALUES (3, 'b031820b-e3af-49fb-bd6e-722e1064dac2', 'draft', 'in_use', 'erika', '2027-01-02 14:36:09.141824+00');
INSERT INTO strata_server.status_events VALUES (4, 'b031820b-e3af-49fb-bd6e-722e1064dac2', 'in_use', 'archived', 'erika', '2027-01-02 14:36:11.208664+00');
INSERT INTO strata_server.status_events VALUES (5, '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', 'draft', 'in_use', 'erika', '2027-01-02 14:36:19.426549+00');
INSERT INTO strata_server.status_events VALUES (6, '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', 'in_use', 'archived', 'erika', '2027-01-02 14:36:21.474705+00');
INSERT INTO strata_server.status_events VALUES (7, '7623f247-2bb1-4988-9b81-cfef1d7cd6ca', 'archived', 'deletable', 'erika', '2027-01-02 14:36:23.511305+00');
INSERT INTO strata_server.text_extractions VALUES ('1c432b47-17e6-405a-952d-7e0f6a5b2ea9', 1, 'stored', 1, '2027-01-02 14:35:52.717473+00');
INSERT INTO strata_server.text_extractions VALUES ('52f0721f-7640-4e1c-9b94-085e522dbc0a', 1, 'stored', 1, '2027-01-02 14:36:00.923047+00');
INSERT INTO strata_server.text_extractions VALUES ('b031820b-e3af-49fb-bd6e-722e1064dac2', 2, 'stored', 1, '2027-01-02 14:36:07.109591+00');
INSERT INTO strata_server.text_extractions VALUES ('bf991027-5a92-4833-b4dc-ca52d6682fe0', 1, 'stored', 1, '2027-01-02 14:36:31.777498+00');
INSERT INTO strata_server.text_extractions VALUES ('8512a970-0860-44fc-93a9-462e44ab7e0b', 3, 'stored', 1, '2027-01-02 14:36:33.792581+00');
INSERT INTO strata_server.users VALUES ('workflow', 'Workflow engine', NULL, false, false, true, NULL, NULL, '2027-01-02 14:34:53.325921+00');
INSERT INTO strata_server.users VALUES ('text-extraction', 'Text extraction', NULL, false, false, true, NULL, NULL, '2027-01-02 14:34:53.337492+00');
INSERT INTO strata_server.users VALUES ('admin', 'Alex Verwaltung', NULL, true, false, false, NULL, NULL, '2027-01-02 14:35:07.528933+00');
INSERT INTO strata_server.users VALUES ('erika', 'Erika Sommer', NULL, false, false, false, NULL, NULL, '2027-01-02 14:35:09.599843+00');
INSERT INTO strata_server.users VALUES ('nora', 'Nora Berg', NULL, false, false, false, NULL, NULL, '2027-01-02 14:35:11.68316+00');
INSERT INTO strata_server.users VALUES ('jonas', 'Jonas Wald', NULL, false, false, false, NULL, NULL, '2027-01-02 14:35:13.744602+00');
INSERT INTO strata_workflow._sqlx_migrations VALUES (1, 'initial', '2027-01-02 14:34:58.964709+00', true, '\x9594262ae15caa3272908e573f12e988027daff544c8223a75a85f79d88d28c3e0d1c6277034d16b045c1de4eb94b4af', 4476083);
INSERT INTO strata_workflow.flows VALUES ('630d7803-a1a3-4eb6-8d4c-fb428da6788a', '{"id": "630d7803-a1a3-4eb6-8d4c-fb428da6788a", "name": "Eingangsrechnungen", "edges": [{"to": "ablage", "from": "start"}], "nodes": [{"id": "start", "kind": "trigger", "config": null}, {"id": "ablage", "kind": "step", "config": {"action": "move", "target": "/Rechnungen"}}], "owner": "Buchhaltung"}');
SELECT pg_catalog.setval('strata_server.audit_log_seq_seq', 104, true);
SELECT pg_catalog.setval('strata_server.deletions_seq_seq', 1, true);
SELECT pg_catalog.setval('strata_server.dossier_entries_seq_seq', 1, true);
SELECT pg_catalog.setval('strata_server.retention_notifications_seq_seq', 1, false);
SELECT pg_catalog.setval('strata_workflow.runs_seq_seq', 1, false);
ALTER TABLE ONLY strata_server._sqlx_migrations
    ADD CONSTRAINT _sqlx_migrations_pkey PRIMARY KEY (version);
ALTER TABLE ONLY strata_server.audit_log
    ADD CONSTRAINT audit_log_pkey PRIMARY KEY (seq);
ALTER TABLE ONLY strata_server.blobs
    ADD CONSTRAINT blobs_pkey PRIMARY KEY (id);
ALTER TABLE ONLY strata_server.deletions
    ADD CONSTRAINT deletions_document_key UNIQUE (document);
ALTER TABLE ONLY strata_server.deletions
    ADD CONSTRAINT deletions_pkey PRIMARY KEY (seq);
ALTER TABLE ONLY strata_server.document_search
    ADD CONSTRAINT document_search_pkey PRIMARY KEY (document);
ALTER TABLE ONLY strata_server.document_texts
    ADD CONSTRAINT document_texts_pkey PRIMARY KEY (document);
ALTER TABLE ONLY strata_server.document_types
    ADD CONSTRAINT document_types_pkey PRIMARY KEY (name);
ALTER TABLE ONLY strata_server.document_versions
    ADD CONSTRAINT document_versions_pkey PRIMARY KEY (document, version);
ALTER TABLE ONLY strata_server.documents
    ADD CONSTRAINT documents_pkey PRIMARY KEY (id);
ALTER TABLE ONLY strata_server.dossier_entries
    ADD CONSTRAINT dossier_entries_dossier_document_key UNIQUE (dossier, document);
ALTER TABLE ONLY strata_server.dossier_entries
    ADD CONSTRAINT dossier_entries_pkey PRIMARY KEY (id);
ALTER TABLE ONLY strata_server.dossiers
    ADD CONSTRAINT dossiers_pkey PRIMARY KEY (id);
ALTER TABLE ONLY strata_server.folders
    ADD CONSTRAINT folders_path_key UNIQUE (path);
ALTER TABLE ONLY strata_server.folders
    ADD CONSTRAINT folders_pkey PRIMARY KEY (id);
ALTER TABLE ONLY strata_server.group_members
    ADD CONSTRAINT group_members_pkey PRIMARY KEY (group_name, user_name, from_sso);
ALTER TABLE ONLY strata_server.groups
    ADD CONSTRAINT groups_pkey PRIMARY KEY (name);
ALTER TABLE ONLY strata_server.login_attempts
    ADD CONSTRAINT login_attempts_pkey PRIMARY KEY (name);
ALTER TABLE ONLY strata_server.retention_notifications
    ADD CONSTRAINT retention_notifications_document_key UNIQUE (document);
ALTER TABLE ONLY strata_server.retention_notifications
    ADD CONSTRAINT retention_notifications_pkey PRIMARY KEY (seq);
ALTER TABLE ONLY strata_server.settings
    ADD CONSTRAINT settings_pkey PRIMARY KEY (key);
ALTER TABLE ONLY strata_server.status_events
    ADD CONSTRAINT status_events_pkey PRIMARY KEY (seq);
ALTER TABLE ONLY strata_server.text_extractions
    ADD CONSTRAINT text_extractions_pkey PRIMARY KEY (document);
ALTER TABLE ONLY strata_server.tokens
    ADD CONSTRAINT tokens_hash_key UNIQUE (hash);
ALTER TABLE ONLY strata_server.tokens
    ADD CONSTRAINT tokens_pkey PRIMARY KEY (id);
ALTER TABLE ONLY strata_server.users
    ADD CONSTRAINT users_pkey PRIMARY KEY (name);
ALTER TABLE ONLY strata_server.users
    ADD CONSTRAINT users_sso_issuer_sso_subject_key UNIQUE (sso_issuer, sso_subject);
ALTER TABLE ONLY strata_workflow._sqlx_migrations
    ADD CONSTRAINT _sqlx_migrations_pkey PRIMARY KEY (version);
ALTER TABLE ONLY strata_workflow.flows
    ADD CONSTRAINT flows_pkey PRIMARY KEY (id);
ALTER TABLE ONLY strata_workflow.runs
    ADD CONSTRAINT runs_pkey PRIMARY KEY (id);
CREATE INDEX audit_log_subject ON strata_server.audit_log USING btree (subject, seq);
CREATE INDEX document_search_content ON strata_server.document_search USING gin (content strata_server.gin_trgm_ops);
CREATE INDEX document_search_words ON strata_server.document_search USING gin (words);
CREATE UNIQUE INDEX document_types_name ON strata_server.document_types USING btree (lower(name));
CREATE INDEX document_versions_blob ON strata_server.document_versions USING btree (blob);
CREATE INDEX documents_doc_type ON strata_server.documents USING btree (doc_type);
CREATE INDEX documents_folder ON strata_server.documents USING btree (folder);
CREATE INDEX documents_status ON strata_server.documents USING btree (status);
CREATE INDEX dossier_entries_document ON strata_server.dossier_entries USING btree (document);
CREATE INDEX folders_parent ON strata_server.folders USING btree (parent);
CREATE INDEX group_members_user ON strata_server.group_members USING btree (user_name);
CREATE UNIQUE INDEX groups_name ON strata_server.groups USING btree (lower(name));
CREATE INDEX tokens_user ON strata_server.tokens USING btree (user_name);
CREATE INDEX runs_flow ON strata_workflow.runs USING btree (flow, seq);
CREATE TRIGGER append_only BEFORE DELETE OR UPDATE OR TRUNCATE ON strata_server.audit_log FOR EACH STATEMENT EXECUTE FUNCTION strata_server.forbid_change();
CREATE TRIGGER append_only BEFORE DELETE OR UPDATE OR TRUNCATE ON strata_server.deletions FOR EACH STATEMENT EXECUTE FUNCTION strata_server.forbid_change();
CREATE TRIGGER search_index AFTER INSERT OR DELETE OR UPDATE ON strata_server.document_texts FOR EACH ROW EXECUTE FUNCTION strata_server.index_changed_text();
CREATE TRIGGER search_index AFTER INSERT ON strata_server.documents FOR EACH ROW EXECUTE FUNCTION strata_server.index_changed_document();
CREATE TRIGGER search_index_update AFTER UPDATE ON strata_server.documents FOR EACH ROW WHEN (((old.title IS DISTINCT FROM new.title) OR (old.keywords IS DISTINCT FROM new.keywords) OR (old.metadata IS DISTINCT FROM new.metadata) OR (old.doc_type IS DISTINCT FROM new.doc_type))) EXECUTE FUNCTION strata_server.index_changed_document();
ALTER TABLE ONLY strata_server.document_search
    ADD CONSTRAINT document_search_document_fkey FOREIGN KEY (document) REFERENCES strata_server.documents(id) ON DELETE CASCADE;
ALTER TABLE ONLY strata_server.document_texts
    ADD CONSTRAINT document_texts_document_fkey FOREIGN KEY (document) REFERENCES strata_server.documents(id) ON DELETE CASCADE;
ALTER TABLE ONLY strata_server.document_versions
    ADD CONSTRAINT document_versions_blob_fkey FOREIGN KEY (blob) REFERENCES strata_server.blobs(id);
ALTER TABLE ONLY strata_server.document_versions
    ADD CONSTRAINT document_versions_document_fkey FOREIGN KEY (document) REFERENCES strata_server.documents(id) ON DELETE CASCADE;
ALTER TABLE ONLY strata_server.documents
    ADD CONSTRAINT documents_doc_type_fkey FOREIGN KEY (doc_type) REFERENCES strata_server.document_types(name) ON UPDATE CASCADE;
ALTER TABLE ONLY strata_server.documents
    ADD CONSTRAINT documents_folder_fkey FOREIGN KEY (folder) REFERENCES strata_server.folders(path) ON UPDATE CASCADE;
ALTER TABLE ONLY strata_server.documents
    ADD CONSTRAINT documents_id_current_version_fkey FOREIGN KEY (id, current_version) REFERENCES strata_server.document_versions(document, version);
ALTER TABLE ONLY strata_server.dossier_entries
    ADD CONSTRAINT dossier_entries_document_fkey FOREIGN KEY (document) REFERENCES strata_server.documents(id) ON DELETE CASCADE;
ALTER TABLE ONLY strata_server.dossier_entries
    ADD CONSTRAINT dossier_entries_dossier_fkey FOREIGN KEY (dossier) REFERENCES strata_server.dossiers(id) ON DELETE CASCADE;
ALTER TABLE ONLY strata_server.folders
    ADD CONSTRAINT folders_parent_fkey FOREIGN KEY (parent) REFERENCES strata_server.folders(path) ON UPDATE CASCADE;
ALTER TABLE ONLY strata_server.group_members
    ADD CONSTRAINT group_members_group_name_fkey FOREIGN KEY (group_name) REFERENCES strata_server.groups(name) ON DELETE CASCADE;
ALTER TABLE ONLY strata_server.group_members
    ADD CONSTRAINT group_members_user_name_fkey FOREIGN KEY (user_name) REFERENCES strata_server.users(name);
ALTER TABLE ONLY strata_server.text_extractions
    ADD CONSTRAINT text_extractions_document_fkey FOREIGN KEY (document) REFERENCES strata_server.documents(id) ON DELETE CASCADE;
ALTER TABLE ONLY strata_server.tokens
    ADD CONSTRAINT tokens_user_name_fkey FOREIGN KEY (user_name) REFERENCES strata_server.users(name);
ALTER TABLE ONLY strata_workflow.runs
    ADD CONSTRAINT runs_flow_fkey FOREIGN KEY (flow) REFERENCES strata_workflow.flows(id);
