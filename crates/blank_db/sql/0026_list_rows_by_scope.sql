-- One page of a list's rows, all of them or only one process's (see blank.list_scopes).
-- cells holds every shown cell as text made ready to read: numbers with digit grouping,
-- dates as month and day (with the year when it is not this year), or the column's own
-- to_char pattern from the list's "formats". keys holds, for each shown cell, the key of
-- the sheet it opens, or NULL. A scope is ignored when the list is not split.
DROP FUNCTION blank.list_rows(text, integer, integer);
CREATE FUNCTION blank.list_rows(list_id text, row_limit integer, row_offset integer,
                                scope text DEFAULT NULL)
RETURNS TABLE (cells text[], keys text[])
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    cell_list    text;
    key_list     text;
    scope_column text;
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_class c
                    WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
                      AND c.relkind IN ('r', 'p', 'v', 'm')
                      AND blank.list_settings(obj_description(c.oid, 'pg_class')) IS NOT NULL) THEN
        RAISE EXCEPTION 'there is no list "%"', list_id;
    END IF;

    SELECT string_agg(
               CASE
                   WHEN s.category IN ('N', 'D') AND jsonb_typeof(s.settings->'formats'->(s.name)) = 'string'
                       THEN format('to_char(t.%I, %L)', s.name, s.settings->'formats'->>(s.name))
                   WHEN s.category = 'N' AND s.type_id IN ('int2'::regtype, 'int4'::regtype, 'int8'::regtype)
                       THEN format('to_char(t.%I, ''FM999,999,999,999,999,990'')', s.name)
                   WHEN s.category = 'N'
                       THEN format('rtrim(to_char(t.%I, ''FM999,999,999,999,999,990.999999''), ''.'')', s.name)
                   WHEN s.type_id = 'date'::regtype
                       THEN format('to_char(t.%1$I, CASE WHEN date_part(''year'', t.%1$I) = date_part(''year'', current_date) THEN ''Mon FMDD'' ELSE ''Mon FMDD, YYYY'' END)', s.name)
                   WHEN s.type_id IN ('timestamp'::regtype, 'timestamptz'::regtype)
                       THEN format('to_char(t.%1$I, CASE WHEN date_part(''year'', t.%1$I) = date_part(''year'', current_date) THEN ''Mon FMDD, FMHH12:MI am'' ELSE ''Mon FMDD, YYYY'' END)', s.name)
                   ELSE format('t.%I::text', s.name)
               END, ', ' ORDER BY s.place),
           string_agg(
               CASE WHEN s.key_column IS NULL THEN 'NULL' ELSE format('t.%I::text', s.key_column) END,
               ', ' ORDER BY s.place)
      INTO cell_list, key_list
      FROM blank.list_shape(list_id) s
     WHERE s.shown;

    IF scope IS NOT NULL THEN
        scope_column := blank.list_scope_column(list_id);
    END IF;

    RETURN QUERY EXECUTE format(
        'SELECT ARRAY[%s]::text[], ARRAY[%s]::text[] FROM org.%I t%s LIMIT $1 OFFSET $2',
        cell_list, key_list, list_id,
        CASE WHEN scope_column IS NULL THEN '' ELSE format(' WHERE t.%I::text = $3', scope_column) END)
        USING greatest(row_limit, 0), greatest(row_offset, 0), scope;
END
$$;

REVOKE ALL ON FUNCTION blank.list_rows(text, integer, integer, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_rows(text, integer, integer, text) TO org;
