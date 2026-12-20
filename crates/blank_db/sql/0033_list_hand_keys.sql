-- A list's "rows" declaration maps each primary key column of its table to the view
-- column that holds it. A view column that only serves as such a key is not shown, like
-- one that only serves as a link's key: it is hidden unless it opens a sheet itself.
-- Each row of a declared list also carries its key object for changes a person makes by
-- hand.

-- A list's columns as the window needs them, shown or not. A column only named in the
-- "rows" key is not shown, unless it opens a sheet itself.
CREATE OR REPLACE FUNCTION blank.list_shape(list_id text)
RETURNS TABLE (settings jsonb, name text, place integer, type_id oid, category text,
               sheet text, key_column text, shown boolean)
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    WITH cols AS (
        SELECT blank.list_settings(obj_description(c.oid, 'pg_class')) AS settings,
               a.attname::text AS name, a.attnum::integer AS place, a.atttypid AS type_id,
               t.typcategory::text AS category
          FROM pg_class c
          JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
          JOIN pg_type t ON t.oid = a.atttypid
         WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
           AND c.relkind IN ('r', 'p', 'v', 'm')
           AND blank.list_settings(obj_description(c.oid, 'pg_class')) IS NOT NULL
    ), links AS (
        -- A link counts only when it names a sheet and a column the list really has.
        SELECT c.name, l.value->>'sheet' AS sheet, l.value->>'key' AS key_column
          FROM cols c
          JOIN LATERAL jsonb_each(CASE WHEN jsonb_typeof(c.settings->'links') = 'object'
                                       THEN c.settings->'links' ELSE '{}'::jsonb END) l
            ON l.key = c.name
         WHERE jsonb_typeof(l.value) = 'object'
           AND jsonb_typeof(l.value->'sheet') = 'string'
           AND (l.value->>'sheet') ~ '^[a-z][a-z0-9_]{0,47}$'
           AND jsonb_typeof(l.value->'key') = 'string'
           AND EXISTS (SELECT 1 FROM cols k WHERE k.name = l.value->>'key')
    ), row_keys AS (
        SELECT k.value #>> '{}' AS view_column
          FROM (SELECT blank.list_row_key_map(list_id) AS map) m
          JOIN LATERAL jsonb_each(coalesce(m.map, '{}'::jsonb)) AS k ON true
    )
    SELECT c.settings, c.name, c.place, c.type_id, c.category, l.sheet, l.key_column,
           (l.name IS NOT NULL OR (NOT EXISTS (SELECT 1 FROM links k WHERE k.key_column = c.name)
                                   AND NOT EXISTS (SELECT 1 FROM row_keys k WHERE k.view_column = c.name)))
           AND NOT coalesce(jsonb_typeof(c.settings->'scope') = 'string'
                            AND c.settings->>'scope' = c.name, false)
      FROM cols c LEFT JOIN links l ON l.name = c.name
$$;

-- One page of a list's rows, all of them or only one process's (see blank.list_scopes).
-- cells holds every shown cell as text made ready to read. keys holds, for each shown
-- cell, the key of the sheet it opens, or NULL. row_key holds the row's key object, or
-- NULL when the list declares no "rows" key.
DROP FUNCTION blank.list_rows(text, integer, integer, text);
CREATE FUNCTION blank.list_rows(list_id text, row_limit integer, row_offset integer,
                                scope text DEFAULT NULL)
RETURNS TABLE (cells text[], keys text[], row_key jsonb)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    cell_list     text;
    key_list      text;
    key_expr      text;
    row_key_map   jsonb;
    scope_column  text;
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

    row_key_map := blank.list_row_key_map(list_id);
    IF row_key_map IS NULL THEN
        key_expr := 'NULL::jsonb';
    ELSE
        SELECT format('jsonb_build_object(%s)',
                      string_agg(format('%L, t.%I', k.key, k.value #>> '{}'), ', ' ORDER BY k.key))
          INTO key_expr
          FROM jsonb_each(row_key_map) AS k;
    END IF;

    IF scope IS NOT NULL THEN
        scope_column := blank.list_scope_column(list_id);
    END IF;

    RETURN QUERY EXECUTE format(
        'SELECT ARRAY[%s]::text[], ARRAY[%s]::text[], %s FROM org.%I t%s LIMIT $1 OFFSET $2',
        cell_list, key_list, key_expr, list_id,
        CASE WHEN scope_column IS NULL THEN '' ELSE format(' WHERE t.%I::text = $3', scope_column) END)
        USING greatest(row_limit, 0), greatest(row_offset, 0), scope;
END
$$;

REVOKE ALL ON FUNCTION blank.list_rows(text, integer, integer, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_rows(text, integer, integer, text) TO org;
