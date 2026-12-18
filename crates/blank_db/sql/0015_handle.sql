-- The workspace handles facts of a kind with its own function org.on_<kind>(jsonb). It gets
-- the fact's typed values and returns what to prepare, one JSON object each:
--   {"card": {...}, "changes": [...], "held": false}
-- "card" is what the Today row says. "changes" are row changes for blank.apply_changes,
-- applied only when a person approves. "held" makes a row that is shown but cannot be approved.
-- Blank calls it inside a read-only transaction, so a handler can read anything in org and
-- change nothing.

-- Whether the workspace has a function for facts of this kind.
CREATE FUNCTION blank.has_handler(kind text) RETURNS boolean
LANGUAGE sql
STABLE
AS $$
    SELECT CASE WHEN kind ~ '^[a-z][a-z0-9_]{0,47}$'
                THEN to_regprocedure(format('org.%I(jsonb)', 'on_' || kind)) IS NOT NULL
                ELSE false
           END
$$;

-- Runs the workspace's function for a fact and returns what it wants prepared.
CREATE FUNCTION blank.handle(kind text, fact jsonb) RETURNS SETOF jsonb
LANGUAGE plpgsql
AS $$
BEGIN
    IF current_user <> 'org' THEN
        RAISE EXCEPTION 'blank.handle is only for role org';
    END IF;
    IF NOT blank.has_handler(kind) THEN
        RAISE EXCEPTION 'the workspace has nothing that handles "%"', coalesce(kind, '');
    END IF;
    RETURN QUERY EXECUTE format('SELECT to_jsonb(h) FROM org.%I($1) AS h', 'on_' || kind)
        USING fact;
END
$$;

REVOKE ALL ON FUNCTION blank.has_handler(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.handle(text, jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.has_handler(text) TO org;
GRANT EXECUTE ON FUNCTION blank.handle(text, jsonb) TO org;
