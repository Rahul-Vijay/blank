-- A list can show up to four figures above its table. Its settings then name a function
-- of the workspace:
--   "tiles": "job_tiles"
-- Blank calls org.job_tiles(scope text) with NULL for the whole list, and with a
-- process's name for the rows of that process. The function returns a JSON list of
-- blocks; only number and progress blocks count. NULL when there is no such list, it
-- names no function, the workspace has no such function, or the function failed. The
-- list still opens.
CREATE FUNCTION blank.list_tiles(list_id text, scope text DEFAULT NULL) RETURNS jsonb
LANGUAGE plpgsql
AS $$
DECLARE
    named text;
    built jsonb;
BEGIN
    IF current_user <> 'org' THEN
        RAISE EXCEPTION 'blank.list_tiles is only for role org';
    END IF;
    SELECT s.settings->>'tiles' INTO named
      FROM (SELECT blank.list_settings(obj_description(c.oid, 'pg_class')) AS settings
              FROM pg_class c
             WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
               AND c.relkind IN ('r', 'p', 'v', 'm')) s
     WHERE jsonb_typeof(s.settings->'tiles') = 'string';
    IF named IS NULL OR named !~ '^[a-z][a-z0-9_]{0,62}$'
       OR to_regprocedure(format('org.%I(text)', named)) IS NULL THEN
        RETURN NULL;
    END IF;
    BEGIN
        EXECUTE format('SELECT to_jsonb(org.%I($1))', named) INTO built USING scope;
    EXCEPTION WHEN others THEN
        -- Figures that cannot be worked out are left out. The list still opens.
        RETURN NULL;
    END;
    RETURN built;
END
$$;

REVOKE ALL ON FUNCTION blank.list_tiles(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_tiles(text, text) TO org;
