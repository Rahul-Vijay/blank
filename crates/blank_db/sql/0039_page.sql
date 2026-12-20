-- Runs the workspace's function for one page and returns what it built. Blank calls it
-- inside a read-only transaction, so the function can read anything in org and change
-- nothing.
CREATE FUNCTION blank.page(page_id text) RETURNS jsonb
LANGUAGE plpgsql
SET search_path = pg_catalog
AS $$
DECLARE
    built jsonb;
BEGIN
    IF current_user <> 'org' THEN
        RAISE EXCEPTION 'blank.page is only for role org';
    END IF;
    IF NOT blank.has_page(page_id) THEN
        RAISE EXCEPTION 'the workspace has no page "%"', coalesce(page_id, '');
    END IF;
    EXECUTE format('SELECT to_jsonb(org.%I())', 'page_' || page_id) INTO built;
    RETURN built;
END
$$;

REVOKE ALL ON FUNCTION blank.page(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.page(text) TO org;
