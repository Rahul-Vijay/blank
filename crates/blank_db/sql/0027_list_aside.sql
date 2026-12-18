-- A list can say one line beside its title: what its rows add up to, or anything else
-- worth knowing at a glance. Its settings then name a function of the workspace:
--   "aside": "lead_total"
-- Blank calls org.lead_total(scope text) with NULL for the whole list, and with a
-- process's name for the rows of that process. What the function returns is shown as it
-- is, so it writes the line the way people should read it: '$312,400 open'.
-- Blank calls it inside a read-only transaction, so it can read anything in org and
-- change nothing.

-- What a list says beside its title, about all of it or about one of its processes. NULL
-- when it says nothing: there is no such list, it names no function, the workspace has no
-- such function, or the function failed.
CREATE FUNCTION blank.list_aside(list_id text, scope text DEFAULT NULL) RETURNS text
LANGUAGE plpgsql
AS $$
DECLARE
    named text;
    said  text;
BEGIN
    IF current_user <> 'org' THEN
        RAISE EXCEPTION 'blank.list_aside is only for role org';
    END IF;
    SELECT s.settings->>'aside' INTO named
      FROM (SELECT blank.list_settings(obj_description(c.oid, 'pg_class')) AS settings
              FROM pg_class c
             WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
               AND c.relkind IN ('r', 'p', 'v', 'm')) s
     WHERE jsonb_typeof(s.settings->'aside') = 'string';
    IF named IS NULL OR named !~ '^[a-z][a-z0-9_]{0,62}$'
       OR to_regprocedure(format('org.%I(text)', named)) IS NULL THEN
        RETURN NULL;
    END IF;
    BEGIN
        EXECUTE format('SELECT (org.%I($1))::text', named) INTO said USING scope;
    EXCEPTION WHEN others THEN
        -- A line that cannot be worked out is left out. The list still opens.
        RETURN NULL;
    END;
    -- One line, and not a long one: blanks and line breaks become single blanks.
    said := btrim(regexp_replace(said, '\s+', ' ', 'g'));
    RETURN nullif(btrim(left(said, 80)), '');
END
$$;

REVOKE ALL ON FUNCTION blank.list_aside(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_aside(text, text) TO org;
