-- A cell in a list can open a sheet (see blank.sheet). The list's settings say which:
--   "links": {"Customer": {"sheet": "customer", "key": "customer_id"}}
-- A cell under "Customer" then opens the sheet "customer" for the value the same row holds
-- in column customer_id. A column that only serves as another column's key is not shown:
-- one that is named as a key and opens no sheet itself.

-- A list's columns as the window needs them, shown or not.
CREATE FUNCTION blank.list_shape(list_id text)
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
    )
    SELECT c.settings, c.name, c.place, c.type_id, c.category, l.sheet, l.key_column,
           l.name IS NOT NULL OR NOT EXISTS (SELECT 1 FROM links k WHERE k.key_column = c.name)
      FROM cols c LEFT JOIN links l ON l.name = c.name
$$;

-- A list's shown columns in order. kind is 'number', 'date', 'flag' or 'text'. sheet is the
-- sheet a cell in this column opens, if it opens one.
DROP FUNCTION blank.list_columns(text);
CREATE FUNCTION blank.list_columns(list_id text) RETURNS TABLE (name text, kind text, sheet text)
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT s.name,
           CASE s.category WHEN 'N' THEN 'number' WHEN 'D' THEN 'date' WHEN 'B' THEN 'flag' ELSE 'text' END,
           s.sheet
      FROM blank.list_shape(list_id) s
     WHERE s.shown
     ORDER BY s.place
$$;

-- One page of a list's rows. cells holds every shown cell as text made ready to read:
-- numbers with digit grouping, dates as month and day (with the year when it is not this
-- year), or the column's own to_char pattern from the list's "formats". keys holds, for
-- each shown cell, the key of the sheet it opens, or NULL.
DROP FUNCTION blank.list_rows(text, integer, integer);
CREATE FUNCTION blank.list_rows(list_id text, row_limit integer, row_offset integer)
RETURNS TABLE (cells text[], keys text[])
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    cell_list text;
    key_list  text;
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

    RETURN QUERY EXECUTE format(
        'SELECT ARRAY[%s]::text[], ARRAY[%s]::text[] FROM org.%I t LIMIT $1 OFFSET $2',
        cell_list, key_list, list_id)
        USING greatest(row_limit, 0), greatest(row_offset, 0);
END
$$;

REVOKE ALL ON FUNCTION blank.list_shape(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.list_columns(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.list_rows(text, integer, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_shape(text) TO org;
GRANT EXECUTE ON FUNCTION blank.list_columns(text) TO org;
GRANT EXECUTE ON FUNCTION blank.list_rows(text, integer, integer) TO org;
