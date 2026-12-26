-- One row of a list's board found by its table row key, when it matches the tab, search
-- words and filters: its board column, the display text of the board's name, detail and
-- amount columns, its row key and the sheet a click opens, as in blank.list_board_rows.
-- Returned with no rows when the list declares no rows or the key is not a row of it.
CREATE FUNCTION blank.list_board_row(
    list_id text,
    row_key_in jsonb,
    scope text,
    search_words text[],
    filters jsonb)
RETURNS TABLE (by_value text, name text, detail text, amount text, row_key jsonb,
               open_kind text, open_key text)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    settings jsonb; board jsonb; by_col text; name_col text; detail_col text;
    amount_col text; click_sheet text; click_key text; by_expr text; name_expr text;
    detail_expr text; amount_expr text; open_expr text; key_expr text; row_key_expr text;
    row_key_map jsonb; where_sql text; key_sql text;
BEGIN
    IF jsonb_typeof(row_key_in) IS DISTINCT FROM 'object' THEN
        RETURN;
    END IF;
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

    name_col := nullif(board->>'name', '');
    IF name_col IS NULL THEN
        SELECT s.name INTO name_col
          FROM blank.list_shape(list_id) s
         WHERE s.shown
         ORDER BY s.place
         LIMIT 1;
    END IF;
    name_expr := format('coalesce(%s, %L)',
                        coalesce(blank.list_cell_expr(list_id, name_col), 'NULL'), '');
    detail_expr := format('coalesce(%s, %L)',
                          coalesce(blank.list_cell_expr(list_id, nullif(board->>'detail', '')), 'NULL'), '');
    amount_expr := format('coalesce(%s, %L)',
                          coalesce(blank.list_cell_expr(list_id, nullif(board->>'amount', '')), 'NULL'), '');

    SELECT s.sheet, s.key_column INTO click_sheet, click_key
      FROM blank.list_shape(list_id) s
     WHERE s.shown AND s.category NOT IN ('N', 'D', 'B')
     ORDER BY s.place
     LIMIT 1;
    IF click_sheet IS NULL OR click_key IS NULL THEN
        open_expr := 'NULL::text';
        key_expr := 'NULL::text';
    ELSE
        open_expr := quote_literal(click_sheet);
        key_expr := format('t.%I::text', click_key);
    END IF;

    row_key_map := blank.list_row_key_map(list_id);
    IF row_key_map IS NULL THEN
        RETURN;
    END IF;
    SELECT format('jsonb_build_object(%s)',
                  string_agg(format('%L, t.%I', k.key, k.value #>> '{}'), ', ' ORDER BY k.key))
      INTO row_key_expr
      FROM jsonb_each(row_key_map) AS k;
    SELECT string_agg(format('t.%I::text = $4::jsonb->>%L', k.value #>> '{}', k.key),
                      ' AND ' ORDER BY k.key)
      INTO key_sql
      FROM jsonb_each(row_key_map) AS k;

    where_sql := blank.list_filter_where(list_id, filters)
                 || blank.list_search_where(list_id, search_words)
                 || ' AND ' || key_sql;
    RETURN QUERY EXECUTE format(
        'SELECT nullif(%s, '''') AS by_value, %s AS name, %s AS detail, %s AS amount, '
        '%s AS row_key, %s AS open_kind, %s AS open_key FROM org.%I t%s',
        by_expr, name_expr, detail_expr, amount_expr, row_key_expr, open_expr, key_expr,
        list_id, where_sql)
        USING scope, filters, search_words, row_key_in;
END
$$;

REVOKE ALL ON FUNCTION blank.list_board_row(text, jsonb, text, text[], jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_board_row(text, jsonb, text, text[], jsonb) TO org;
