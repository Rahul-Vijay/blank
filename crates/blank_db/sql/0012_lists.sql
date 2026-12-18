-- A list is a table or view in org whose comment says so, as JSON:
--   COMMENT ON VIEW org.open_leads IS
--     '{"list": {"name": "Leads", "order": 1, "formats": {"Value": "FM$999,999,990"}}}';
-- "name" is what people see (the relation's own name when left out). "order" places it in
-- the top bar. "formats" gives a number or date column a to_char pattern of its own.
-- A list's columns are shown in order, under their own names, so a view names its columns
-- the way people should read them.

-- Reads a comment as list settings. NULL unless it is JSON with a "list" object.
CREATE FUNCTION blank.list_settings(description text) RETURNS jsonb
LANGUAGE plpgsql
IMMUTABLE
AS $$
DECLARE
    doc jsonb;
BEGIN
    IF description IS NULL THEN
        RETURN NULL;
    END IF;
    BEGIN
        doc := description::jsonb;
    EXCEPTION WHEN invalid_text_representation THEN
        RETURN NULL;
    END;
    IF jsonb_typeof(doc) = 'object' AND jsonb_typeof(doc->'list') = 'object' THEN
        RETURN doc->'list';
    END IF;
    RETURN NULL;
END
$$;

-- Every list, in top bar order, with how many rows it holds (NULL when it cannot be counted).
CREATE FUNCTION blank.lists() RETURNS TABLE (id text, name text, row_count bigint)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    r record;
BEGIN
    FOR r IN
        SELECT s.relname, s.settings
          FROM (SELECT c.relname::text AS relname,
                       blank.list_settings(obj_description(c.oid, 'pg_class')) AS settings
                  FROM pg_class c
                 WHERE c.relnamespace = 'org'::regnamespace
                   AND c.relkind IN ('r', 'p', 'v', 'm')) s
         WHERE s.settings IS NOT NULL
         ORDER BY CASE WHEN jsonb_typeof(s.settings->'order') = 'number'
                       THEN (s.settings->'order')::numeric END NULLS LAST,
                  s.relname
    LOOP
        id := r.relname;
        name := coalesce(nullif(r.settings->>'name', ''), r.relname);
        BEGIN
            EXECUTE format('SELECT count(*) FROM org.%I', r.relname) INTO row_count;
        EXCEPTION WHEN others THEN
            -- A list that cannot be read still shows in the top bar, without a count.
            row_count := NULL;
        END;
        RETURN NEXT;
    END LOOP;
END
$$;

REVOKE ALL ON FUNCTION blank.list_settings(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.lists() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_settings(text) TO org;
GRANT EXECUTE ON FUNCTION blank.lists() TO org;
