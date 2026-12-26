-- The ids of the lists a person using Blank may read, in top bar order, without counting
-- their rows. A page only needs to know which lists exist, to keep links to them.
CREATE FUNCTION blank.list_ids() RETURNS TABLE (id text)
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT s.relname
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
$$;
