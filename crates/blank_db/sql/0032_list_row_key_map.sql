-- A list's "rows" declaration names the table a row is and, for each column of its
-- primary key, the view column that holds it. A declaration that is missing or wrong
-- (a table that does not exist, a column the table does not have, a key that is not the
-- table's whole primary key, a view column that is not there) declares nothing:
-- the result is NULL and the list still opens.

-- The key mapping of a list's "rows" declaration: an object from each primary key column
-- of the table to the view column holding its value. NULL when the list declares none
-- or the declaration is wrong.
CREATE FUNCTION blank.list_row_key_map(list_id text) RETURNS jsonb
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
    v        text;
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
        v := v #>> '{}';
        IF v IS NULL OR v = '' THEN
            RETURN NULL;
        END IF;
        IF NOT EXISTS (SELECT 1 FROM pg_attribute a
                        WHERE a.attrelid = view_oid AND a.attname = v
                          AND a.attnum > 0 AND NOT a.attisdropped) THEN
            RETURN NULL;
        END IF;
    END LOOP;
    RETURN key_doc;
END
$$;

REVOKE ALL ON FUNCTION blank.list_row_key_map(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_row_key_map(text) TO org;
