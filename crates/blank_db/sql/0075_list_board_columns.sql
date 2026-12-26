-- The distinct non-empty values of a list's board `by` column among the rows a tab,
-- search words and filters narrow to, in the order the rows first give them. NULL when
-- the list declares no board or no such readable column.
CREATE FUNCTION blank.list_board_columns(
    list_id text,
    scope text,
    search_words text[],
    filters jsonb)
RETURNS TABLE (value text)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    settings jsonb; board jsonb; by_col text; by_expr text; where_sql text;
BEGIN
    SELECT blank.list_settings(obj_description(c.oid, 'pg_class'))
      INTO settings
      FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
       AND c.relkind IN ('r', 'p', 'v', 'm');
    board := settings->'show_as'->'board';
    IF jsonb_typeof(board) IS DISTINCT FROM 'object' THEN
        RETURN;
    END IF;
    by_col := board->>'by';
    IF by_col IS NULL OR by_col = '' THEN
        RETURN;
    END IF;
    SELECT format('t.%I::text', s.name) INTO by_expr
      FROM blank.list_shape(list_id) s
     WHERE s.name = by_col;
    IF by_expr IS NULL THEN
        RETURN;
    END IF;
    where_sql := blank.list_filter_where(list_id, filters)
                 || blank.list_search_where(list_id, search_words);
    RETURN QUERY EXECUTE format(
        'SELECT v FROM ('
        '  SELECT nullif(%s, '''') AS v, row_number() OVER () AS n'
        '    FROM org.%I t%s'
        ') s WHERE v IS NOT NULL GROUP BY v ORDER BY min(n)',
        by_expr, list_id, where_sql)
        USING scope, filters, search_words;
END
$$;

REVOKE ALL ON FUNCTION blank.list_board_columns(text, text, text[], jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_board_columns(text, text, text[], jsonb) TO org;
