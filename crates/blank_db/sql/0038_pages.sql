-- A page is a screen of figures, charts and short lists, named in the top bar after
-- Today and before the lists. A workspace says it has one with a function in org and a
-- comment that says so, as JSON:
--   CREATE FUNCTION org.page_overview() RETURNS jsonb LANGUAGE sql STABLE AS $f$ ... $f$;
--   COMMENT ON FUNCTION org.page_overview() IS '{"page": {"name": "Overview", "order": 1}}';
-- The id of the page is the part of the function's name after page_. The comment gives
-- its name in the top bar (its id when left out) and its order among the pages, lowest
-- first. A function named page_... whose comment does not say so is not a page.

-- Reads a function's comment as page settings. NULL unless it is JSON with a "page"
-- object.
CREATE FUNCTION blank.page_settings(description text) RETURNS jsonb
LANGUAGE plpgsql
IMMUTABLE
AS $$
DECLARE
    doc jsonb;
BEGIN
    IF description IS NULL THEN
        RETURN NULL;
    END IF;
    BEGIN
        doc := description::jsonb;
    EXCEPTION WHEN invalid_text_representation THEN
        RETURN NULL;
    END;
    IF jsonb_typeof(doc) = 'object' AND jsonb_typeof(doc->'page') = 'object' THEN
        RETURN doc->'page';
    END IF;
    RETURN NULL;
END
$$;

-- Whether the workspace has a page with this id.
CREATE FUNCTION blank.has_page(page_id text) RETURNS boolean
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
                       AND blank.page_settings(obj_description(p.oid, 'pg_proc')) IS NOT NULL)
                ELSE false
           END
$$;

-- Every page, in top bar order: lowest "order" first, those without one last, then by
-- id.
CREATE FUNCTION blank.pages() RETURNS TABLE (id text, name text)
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
    )
    SELECT f.id,
           coalesce(nullif(f.settings->>'name', ''), f.id) AS name
      FROM found f
     WHERE f.settings IS NOT NULL
     ORDER BY CASE WHEN jsonb_typeof(f.settings->'order') = 'number'
                   THEN (f.settings->'order')::numeric END NULLS LAST,
              f.id
$$;

REVOKE ALL ON FUNCTION blank.page_settings(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.has_page(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.pages() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.page_settings(text) TO org;
GRANT EXECUTE ON FUNCTION blank.has_page(text) TO org;
GRANT EXECUTE ON FUNCTION blank.pages() TO org;
