-- Runs the workspace's function for one page and returns what it built. Blank calls it
-- inside a read-only transaction, so the function can read anything in org and change
-- nothing.
-- It sets no search_path of its own, so the workspace's function runs with role org's
-- default and can name the tables in org without the schema. Everything blank.page
-- itself calls is named with its schema.
CREATE FUNCTION blank.page(page_id text) RETURNS jsonb
LANGUAGE plpgsql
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
    EXECUTE pg_catalog.format('SELECT pg_catalog.to_jsonb(org.%I())', 'page_' || page_id)
       INTO built;
    RETURN built;
END
$$;

REVOKE ALL ON FUNCTION blank.page(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.page(text) TO org;
