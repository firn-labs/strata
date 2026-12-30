-- Document types with fields (CAPTURE-10, STORE-13), automatic text
-- extraction (CAPTURE-07), and an index for searching (SEARCH-01).

CREATE EXTENSION IF NOT EXISTS pg_trgm;

-- `fields` is an ordered list of definitions, see `strata_common::Field`.
CREATE TABLE document_types (
    name       TEXT PRIMARY KEY,
    fields     JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX document_types_name ON document_types (lower(name));

UPDATE documents SET doc_type = NULL WHERE btrim(doc_type) = '';

-- Types used to be mere text on the document. Spellings that only differ in
-- case become one type.
INSERT INTO document_types (name, fields, created_at)
SELECT min(doc_type), '[]', now() FROM documents WHERE doc_type IS NOT NULL
GROUP BY lower(doc_type);

UPDATE documents d SET doc_type = t.name
FROM document_types t
WHERE lower(d.doc_type) = lower(t.name) AND d.doc_type <> t.name;

ALTER TABLE documents
    ADD FOREIGN KEY (doc_type) REFERENCES document_types (name) ON UPDATE CASCADE;

CREATE INDEX documents_doc_type ON documents (doc_type);

-- Which types may be filed here. NULL: as in the folder above. Empty: any,
-- also documents without a type.
ALTER TABLE folders ADD COLUMN doc_types TEXT[];

-- What became of the attempt to read the text of a document's content.
CREATE TABLE text_extractions (
    document UUID PRIMARY KEY REFERENCES documents ON DELETE CASCADE,
    version  INTEGER NOT NULL,
    outcome  TEXT NOT NULL
        CHECK (outcome IN ('running', 'stored', 'empty', 'unsupported', 'failed')),
    attempts INTEGER NOT NULL,
    at       TIMESTAMPTZ NOT NULL
);

-- Text that is already there stays; everything else is read after the start.
INSERT INTO text_extractions (document, version, outcome, attempts, at)
SELECT d.id, d.current_version, 'stored', 1, t.extracted_at
FROM document_texts t JOIN documents d ON d.id = t.document
WHERE d.current_version IS NOT NULL;

-- Reserves the name under which the server itself stores text.
INSERT INTO users (name, display_name, service, created_at)
VALUES ('text-extraction', 'Text extraction', TRUE, now())
ON CONFLICT DO NOTHING;

-- Everything a search looks at, in two forms: `content` for finding parts of
-- words ("vertrag" in "Mietvertrag"), `words` for other forms of a word
-- ("Verträge") and for ranking. Kept up to date by triggers, so no way of
-- changing a document can bypass the index.
CREATE TABLE document_search (
    document UUID PRIMARY KEY REFERENCES documents ON DELETE CASCADE,
    content  TEXT NOT NULL,
    words    TSVECTOR NOT NULL
);

-- One spelling for text and queries: lower case, composed letters, and no
-- line breaks between words.
CREATE FUNCTION search_form(value TEXT) RETURNS TEXT
LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT regexp_replace(lower(normalize(value, NFC)), '\s+', ' ', 'g')
$$;

CREATE FUNCTION search_words(value TEXT) RETURNS TSVECTOR
LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT to_tsvector('german', value) || to_tsvector('english', value)
$$;

CREATE FUNCTION index_document(id UUID) RETURNS VOID LANGUAGE sql AS $$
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

CREATE FUNCTION index_changed_document() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM index_document(NEW.id);
    RETURN NULL;
END
$$;

CREATE FUNCTION index_changed_text() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM index_document(CASE WHEN TG_OP = 'DELETE' THEN OLD.document ELSE NEW.document END);
    RETURN NULL;
END
$$;

SELECT index_document(id) FROM documents;

-- Built after the table is filled, which is much faster.
CREATE INDEX document_search_content ON document_search USING gin (content gin_trgm_ops);
CREATE INDEX document_search_words ON document_search USING gin (words);

CREATE TRIGGER search_index AFTER INSERT ON documents
    FOR EACH ROW EXECUTE FUNCTION index_changed_document();
CREATE TRIGGER search_index_update AFTER UPDATE ON documents
    FOR EACH ROW
    WHEN ((OLD.title, OLD.keywords, OLD.metadata, OLD.doc_type)
        IS DISTINCT FROM (NEW.title, NEW.keywords, NEW.metadata, NEW.doc_type))
    EXECUTE FUNCTION index_changed_document();
CREATE TRIGGER search_index AFTER INSERT OR UPDATE OR DELETE ON document_texts
    FOR EACH ROW EXECUTE FUNCTION index_changed_text();
