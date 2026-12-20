-- An action is something a person does with one click, the way the workspace does it. A
-- workspace offers an action with a function in org:
--   org.act_<name>(key text, input jsonb) RETURNS jsonb
-- Blank calls it inside a read-only transaction as role org, so it can read anything in
-- org and change nothing itself. From a sheet the key is the sheet's own key; from a page
-- it is NULL.

-- Whether the workspace has an action with this name, taking a key and a JSON input and
-- returning JSON.
CREATE FUNCTION blank.has_act(act_name text) RETURNS boolean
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
                ), false)
                ELSE false
           END
$$;

-- Runs the workspace's function for one action and returns what it built.
CREATE FUNCTION blank.act(act_name text, key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql
AS $$
DECLARE
    built jsonb;
BEGIN
    IF current_user <> 'org' THEN
        RAISE EXCEPTION 'blank.act is only for role org';
    END IF;
    IF NOT blank.has_act(act_name) THEN
        RAISE EXCEPTION 'the workspace has no action "%"', coalesce(act_name, '');
    END IF;
    EXECUTE pg_catalog.format('SELECT org.%I($1::text, $2::jsonb)', 'act_' || act_name)
       INTO built USING key, input;
    RETURN built;
END
$$;

REVOKE ALL ON FUNCTION blank.has_act(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.act(text, text, jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.has_act(text) TO org;
GRANT EXECUTE ON FUNCTION blank.act(text, text, jsonb) TO org;
