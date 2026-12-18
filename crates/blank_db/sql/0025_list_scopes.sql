-- A list can be split by process. Its settings then name the column that says which
-- process a row belongs to:
--   "scope": "Process"
-- That column is not shown. Its values are offered beside the list's title, each with how
-- many rows it has, in the column's own order: the order of an enum's values, or the
-- alphabet for text.

-- The column a list is split by. NULL when it is not split.
CREATE FUNCTION blank.list_scope_column(list_id text) RETURNS text
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT s.name
      FROM blank.list_shape(list_id) s
     WHERE jsonb_typeof(s.settings->'scope') = 'string' AND s.settings->>'scope' = s.name
$$;

-- A list's columns as the window needs them, shown or not. The column the list is split
-- by is not shown, like a column that only serves as another column's key.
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
    )
    SELECT c.settings, c.name, c.place, c.type_id, c.category, l.sheet, l.key_column,
           (l.name IS NOT NULL OR NOT EXISTS (SELECT 1 FROM links k WHERE k.key_column = c.name))
           AND NOT coalesce(jsonb_typeof(c.settings->'scope') = 'string'
                            AND c.settings->>'scope' = c.name, false)
      FROM cols c LEFT JOIN links l ON l.name = c.name
$$;

-- The processes a list is split into, in order, each with how many rows it has. A row
-- whose process is empty belongs to none. No rows when the list is not split or cannot
-- be read. At most twelve.
CREATE FUNCTION blank.list_scopes(list_id text) RETURNS TABLE (name text, row_count bigint)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    scope_column text := blank.list_scope_column(list_id);
    names  text[];
    counts bigint[];
BEGIN
    IF scope_column IS NULL THEN
        RETURN;
    END IF;
    BEGIN
        EXECUTE format(
            'SELECT array_agg(s.name ORDER BY s.place), array_agg(s.row_count ORDER BY s.place)
               FROM (SELECT t.%1$I::text AS name, count(*) AS row_count,
                            row_number() OVER (ORDER BY t.%1$I) AS place
                       FROM org.%2$I t
                      WHERE t.%1$I IS NOT NULL AND t.%1$I::text <> ''''
                      GROUP BY t.%1$I
                      ORDER BY t.%1$I
                      LIMIT 12) s',
            scope_column, list_id)
           INTO names, counts;
    EXCEPTION WHEN others THEN
        -- A list that cannot be read is offered whole.
        RETURN;
    END;
    RETURN QUERY
        SELECT u.name, u.row_count
          FROM unnest(names, counts) WITH ORDINALITY AS u(name, row_count, place)
         ORDER BY u.place;
END
$$;

REVOKE ALL ON FUNCTION blank.list_scope_column(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.list_scopes(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_scope_column(text) TO org;
GRANT EXECUTE ON FUNCTION blank.list_scopes(text) TO org;
