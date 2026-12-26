-- A column a list's timeline names as its "after" column is not shown among the list's
-- columns, like a column that only serves as a key of "links" or of the list's "rows".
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
           AND has_column_privilege(c.oid, a.attnum, 'SELECT')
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
    ), timeline_after AS (
        SELECT c.name AS view_column
          FROM cols c
         WHERE jsonb_typeof(c.settings->'show_as'->'timeline') = 'object'
           AND jsonb_typeof(c.settings->'show_as'->'timeline'->'after') = 'string'
           AND c.settings->'show_as'->'timeline'->>'after' = c.name
    )
    SELECT c.settings, c.name, c.place, c.type_id, c.category, l.sheet, l.key_column,
           (l.name IS NOT NULL OR (NOT EXISTS (SELECT 1 FROM links k WHERE k.key_column = c.name)
                                   AND NOT EXISTS (SELECT 1 FROM row_keys k WHERE k.view_column = c.name)
                                   AND NOT EXISTS (SELECT 1 FROM timeline_after k WHERE k.view_column = c.name)))
           AND NOT coalesce(jsonb_typeof(c.settings->'scope') = 'string'
                            AND c.settings->>'scope' = c.name, false)
      FROM cols c LEFT JOIN links l ON l.name = c.name
$$;
