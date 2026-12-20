-- A page, a sheet or an action shows only when the person using Blank may run its
-- function. A list's link to a sheet the person may not open is no link.
CREATE OR REPLACE FUNCTION blank.has_sheet(kind text) RETURNS boolean
LANGUAGE sql
STABLE
AS $$
    SELECT CASE WHEN kind ~ '^[a-z][a-z0-9_]{0,47}$'
                THEN coalesce((
                    SELECT has_function_privilege(p.oid, 'EXECUTE')
                      FROM pg_proc p
                     WHERE p.oid = to_regprocedure(format('org.%I(text)', 'sheet_' || kind))
                ), false)
                ELSE false
           END
$$;

CREATE OR REPLACE FUNCTION blank.sheets() RETURNS SETOF text
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT DISTINCT substr(p.proname::text, 7)
      FROM pg_proc p
     WHERE p.pronamespace = 'org'::regnamespace
       AND p.proname::text ~ '^sheet_[a-z][a-z0-9_]{0,47}$'
       AND has_function_privilege(p.oid, 'EXECUTE')
       AND blank.has_sheet(substr(p.proname::text, 7))
     ORDER BY 1
$$;

CREATE OR REPLACE FUNCTION blank.has_page(page_id text) RETURNS boolean
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT CASE WHEN page_id ~ '^[a-z][a-z0-9_]{0,47}$'
                THEN EXISTS (
                    SELECT 1
                      FROM pg_proc p
                     WHERE p.pronamespace = 'org'::regnamespace
                       AND p.proname::text = 'page_' || page_id
                       AND p.pronargs = 0
                       AND has_function_privilege(p.oid, 'EXECUTE')
                       AND blank.page_settings(obj_description(p.oid, 'pg_proc')) IS NOT NULL)
                ELSE false
           END
$$;

CREATE OR REPLACE FUNCTION blank.pages() RETURNS TABLE (id text, name text)
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    WITH found AS (
        SELECT substr(p.proname::text, 6) AS id,
               blank.page_settings(obj_description(p.oid, 'pg_proc')) AS settings
          FROM pg_proc p
         WHERE p.pronamespace = 'org'::regnamespace
           AND p.proname::text ~ '^page_[a-z][a-z0-9_]{0,47}$'
           AND p.pronargs = 0
           AND has_function_privilege(p.oid, 'EXECUTE')
    )
    SELECT f.id,
           coalesce(nullif(f.settings->>'name', ''), f.id) AS name
      FROM found f
     WHERE f.settings IS NOT NULL
     ORDER BY CASE WHEN jsonb_typeof(f.settings->'order') = 'number'
                   THEN (f.settings->'order')::numeric END NULLS LAST,
              f.id
$$;

CREATE OR REPLACE FUNCTION blank.has_act(act_name text) RETURNS boolean
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT CASE WHEN act_name ~ '^[a-z][a-z0-9_]{0,47}$'
                THEN coalesce((
                    SELECT p.prorettype = 'jsonb'::regtype
                      FROM pg_proc p
                     WHERE p.oid = pg_catalog.to_regprocedure(
                               pg_catalog.format('org.%I(text, jsonb)', 'act_' || act_name))
                       AND pg_catalog.has_function_privilege(p.oid, 'EXECUTE')
                ), false)
                ELSE false
           END
$$;
