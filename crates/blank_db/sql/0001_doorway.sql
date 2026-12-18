-- The doorway: the only things SQL running as role org may call.
CREATE SCHEMA blank;
GRANT USAGE ON SCHEMA blank TO org;

-- Runs a script as role org. Because the script runs inside a function, it cannot
-- commit or roll back the transaction it is called from.
CREATE FUNCTION blank.run(script text) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    IF current_user <> 'org' THEN
        RAISE EXCEPTION 'blank.run is only for role org';
    END IF;
    EXECUTE script;
END
$$;

REVOKE ALL ON FUNCTION blank.run(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.run(text) TO org;
