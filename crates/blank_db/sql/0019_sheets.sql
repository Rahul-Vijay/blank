-- A sheet is everything about one thing: a customer, a job, an invoice. The workspace
-- builds it with its own function org.sheet_<kind>(key text), which returns one JSON object:
--   {"title": "Northstar Co.", "sub": "Customer since January",
--    "fields": [{"label": "Phone", "value": "(512) 555-0142"}],
--    "groups": [{"name": "Jobs",
--                "rows": [{"name": "December retainer", "detail": "3 of 4 milestones done",
--                          "amount": "Due Dec 22", "sheet": "job", "key": "31"}]}]}
-- A field or a row that names a sheet and a key opens that sheet. NULL means there is no
-- such thing.
-- Blank calls the function inside a read-only transaction, so it can read anything in org
-- and change nothing.

-- Whether the workspace has a sheet of this kind.
CREATE FUNCTION blank.has_sheet(kind text) RETURNS boolean
LANGUAGE sql
STABLE
AS $$
    SELECT CASE WHEN kind ~ '^[a-z][a-z0-9_]{0,47}$'
                THEN to_regprocedure(format('org.%I(text)', 'sheet_' || kind)) IS NOT NULL
                ELSE false
           END
$$;

-- Runs the workspace's function for a sheet and returns what it built.
CREATE FUNCTION blank.sheet(kind text, key text) RETURNS jsonb
LANGUAGE plpgsql
AS $$
DECLARE
    built jsonb;
BEGIN
    IF current_user <> 'org' THEN
        RAISE EXCEPTION 'blank.sheet is only for role org';
    END IF;
    IF NOT blank.has_sheet(kind) THEN
        RAISE EXCEPTION 'the workspace has no sheet "%"', coalesce(kind, '');
    END IF;
    EXECUTE format('SELECT to_jsonb(s) FROM org.%I($1) AS s', 'sheet_' || kind)
       INTO built
      USING key;
    RETURN built;
END
$$;

-- The kinds of sheet the workspace has.
CREATE FUNCTION blank.sheets() RETURNS SETOF text
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT DISTINCT substr(p.proname::text, 7)
      FROM pg_proc p
     WHERE p.pronamespace = 'org'::regnamespace
       AND p.proname::text ~ '^sheet_[a-z][a-z0-9_]{0,47}$'
       AND blank.has_sheet(substr(p.proname::text, 7))
     ORDER BY 1
$$;

REVOKE ALL ON FUNCTION blank.has_sheet(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.sheet(text, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.sheets() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.has_sheet(text) TO org;
GRANT EXECUTE ON FUNCTION blank.sheet(text, text) TO org;
GRANT EXECUTE ON FUNCTION blank.sheets() TO org;
