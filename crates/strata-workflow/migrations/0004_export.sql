-- What the server's complete export takes from here (STORE-06): its only view
-- into this schema. `flows` is what `GET /export` returns, see
-- docs/flow-export-format.md; `settings` is what belongs to the installation.
CREATE VIEW exported_flows AS
SELECT
    jsonb_build_object('format', 'strata-flows', 'version', 2, 'flows',
        COALESCE(jsonb_agg(v.definition ORDER BY v.definition ->> 'name', f.id), '[]')) AS flows,
    COALESCE(jsonb_agg(jsonb_build_object(
        'id', f.id, 'name', v.definition ->> 'name', 'enabled', f.enabled,
        'responsible', v.responsible, 'access', f.access, 'version', f.version,
        'saved_by', v.saved_by, 'saved_at', v.saved_at)
        ORDER BY v.definition ->> 'name', f.id), '[]') AS settings
FROM flows f JOIN flow_versions v ON v.flow = f.id AND v.version = f.version
WHERE f.deleted_at IS NULL;
