-- One page of a list's rows, all of them or only one process's (see blank.list_scopes).
-- cells holds every shown cell as text made ready to read. keys holds, for each shown
-- cell, the key of the sheet it opens, or NULL. row_key holds the row's key object, or
-- NULL when the list declares no "rows" key. The page is picked before any cell is made
-- ready to read.
CREATE OR REPLACE FUNCTION blank.list_rows(list_id text, row_limit integer, row_offset integer,
                                            scope text DEFAULT NULL)
RETURNS TABLE (cells text[], keys text[], row_key jsonb)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    parts         record;
    scope_column  text;
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_class c
                    WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
                      AND c.relkind IN ('r', 'p', 'v', 'm')
                      AND blank.list_settings(obj_description(c.oid, 'pg_class')) IS NOT NULL) THEN
        RAISE EXCEPTION 'there is no list "%"', list_id;
    END IF;

    SELECT * INTO parts FROM blank.list_row_sql(list_id);
    IF scope IS NOT NULL THEN
        scope_column := blank.list_scope_column(list_id);
    END IF;

    RETURN QUERY EXECUTE format(
        'SELECT %s, %s, %s FROM (SELECT * FROM org.%I t%s LIMIT $1 OFFSET $2) t',
        parts.cells, parts.keys, parts.row_key, list_id,
        CASE WHEN scope_column IS NULL THEN '' ELSE format(' WHERE t.%I::text = $3', scope_column) END)
        USING greatest(row_limit, 0), greatest(row_offset, 0), scope;
END
$$;

REVOKE ALL ON FUNCTION blank.list_rows(text, integer, integer, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_rows(text, integer, integer, text) TO org;
