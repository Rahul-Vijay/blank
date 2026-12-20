-- The views a list's comment saves for the person to pick, as JSON, or NULL when it saves
-- none. Blank reads each leniently and keeps only those that name a column the list shows.
CREATE FUNCTION blank.list_views(list_id text) RETURNS jsonb
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT CASE WHEN jsonb_typeof(s.settings->'views') = 'array'
                THEN s.settings->'views' END
      FROM (
          SELECT blank.list_settings(obj_description(c.oid, 'pg_class')) AS settings
            FROM pg_class c
           WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
             AND c.relkind IN ('r', 'p', 'v', 'm')
      ) s
     WHERE s.settings IS NOT NULL
$$;

REVOKE ALL ON FUNCTION blank.list_views(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_views(text) TO org;
