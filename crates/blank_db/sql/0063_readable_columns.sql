-- A column the person using Blank may not read is left out where a list's columns, its
-- row key and the workspace map are worked out, so nothing asks Postgres for it.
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
    )
    SELECT c.settings, c.name, c.place, c.type_id, c.category, l.sheet, l.key_column,
           (l.name IS NOT NULL OR (NOT EXISTS (SELECT 1 FROM links k WHERE k.key_column = c.name)
                                   AND NOT EXISTS (SELECT 1 FROM row_keys k WHERE k.view_column = c.name)))
           AND NOT coalesce(jsonb_typeof(c.settings->'scope') = 'string'
                            AND c.settings->>'scope' = c.name, false)
      FROM cols c LEFT JOIN links l ON l.name = c.name
$$;

CREATE OR REPLACE FUNCTION blank.list_row_key_map(list_id text) RETURNS jsonb
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    settings jsonb;
    rows     jsonb;
    tbl      text;
    view_oid oid;
    tbl_oid  oid;
    key_doc  jsonb;
    pk_cols  text[];
    k        text;
    v        jsonb;
    named    text;
BEGIN
    SELECT c.oid, blank.list_settings(obj_description(c.oid, 'pg_class'))
      INTO view_oid, settings
      FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
       AND c.relkind IN ('r', 'p', 'v', 'm');
    IF settings IS NULL THEN
        RETURN NULL;
    END IF;
    rows := settings->'rows';
    IF jsonb_typeof(rows) IS DISTINCT FROM 'object' THEN
        RETURN NULL;
    END IF;
    IF jsonb_typeof(rows->'table') IS DISTINCT FROM 'string' THEN
        RETURN NULL;
    END IF;
    tbl := rows->>'table';
    IF tbl IS NULL OR tbl = '' THEN
        RETURN NULL;
    END IF;
    key_doc := rows->'key';
    IF jsonb_typeof(key_doc) IS DISTINCT FROM 'object' THEN
        RETURN NULL;
    END IF;
    SELECT c.oid INTO tbl_oid
      FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND c.relname = tbl
       AND c.relkind IN ('r', 'p');
    IF tbl_oid IS NULL THEN
        RETURN NULL;
    END IF;
    SELECT array_agg(a.attname::text ORDER BY k.ord) INTO pk_cols
      FROM pg_index i
     CROSS JOIN LATERAL unnest(i.indkey::smallint[]) WITH ORDINALITY AS k(attnum, ord)
      JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = k.attnum
     WHERE i.indrelid = tbl_oid AND i.indisprimary;
    IF pk_cols IS NULL THEN
        RETURN NULL;
    END IF;
    IF (SELECT count(*) FROM jsonb_object_keys(key_doc)) <> array_length(pk_cols, 1) THEN
        RETURN NULL;
    END IF;
    IF (SELECT count(DISTINCT k.value) FROM jsonb_each_text(key_doc) AS k)
       <> array_length(pk_cols, 1) THEN
        RETURN NULL;
    END IF;
    FOR k, v IN SELECT e.key, e.value FROM jsonb_each(key_doc) AS e LOOP
        IF k <> ALL (pk_cols) THEN
            RETURN NULL;
        END IF;
        IF jsonb_typeof(v) IS DISTINCT FROM 'string' THEN
            RETURN NULL;
        END IF;
        named := v #>> '{}';
        IF named IS NULL OR named = '' THEN
            RETURN NULL;
        END IF;
        IF NOT EXISTS (SELECT 1 FROM pg_attribute a
                        WHERE a.attrelid = view_oid AND a.attname = named
                          AND a.attnum > 0 AND NOT a.attisdropped
                          AND has_column_privilege(view_oid, a.attnum, 'SELECT')) THEN
            RETURN NULL;
        END IF;
    END LOOP;
    RETURN key_doc;
END
$$;

CREATE OR REPLACE FUNCTION blank.workspace_columns(relation oid) RETURNS text
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT string_agg(
               '  ' || quote_ident(a.attname) || ' ' || format_type(a.atttypid, a.atttypmod)
               || CASE WHEN a.attnotnull THEN ' not null' ELSE '' END
               || CASE a.attidentity WHEN 'a' THEN ' generated always as identity'
                                     WHEN 'd' THEN ' generated by default as identity'
                                     ELSE '' END
               || CASE WHEN a.attgenerated = 's'
                         THEN ' generated always as (' || pg_get_expr(d.adbin, d.adrelid) || ') stored'
                       WHEN d.adbin IS NOT NULL
                         THEN ' default ' || pg_get_expr(d.adbin, d.adrelid)
                       ELSE '' END
               || coalesce(' -- ' || nullif(left(btrim(regexp_replace(
                                         col_description(a.attrelid, a.attnum), '\s+', ' ', 'g')), 200), ''), ''),
               E'\n' ORDER BY a.attnum)
      FROM pg_attribute a
      LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
     WHERE a.attrelid = relation AND a.attnum > 0 AND NOT a.attisdropped
       AND has_column_privilege(a.attrelid, a.attnum, 'SELECT')
$$;
