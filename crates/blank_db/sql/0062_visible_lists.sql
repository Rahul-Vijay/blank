-- A list shows in the top bar only when the person using Blank may read its table or view.
-- Everything else stays as it is: a list that cannot be counted still shows, without a count.
CREATE OR REPLACE FUNCTION blank.lists() RETURNS TABLE (id text, name text, row_count bigint)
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
                   AND c.relkind IN ('r', 'p', 'v', 'm')
                   AND (has_table_privilege(c.oid, 'SELECT')
                        OR has_any_column_privilege(c.oid, 'SELECT'))) s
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
