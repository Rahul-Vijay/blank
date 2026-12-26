-- One timeline's rows: each filtered row whose bar touches the days from first_day to
-- last_day, both included, when given (its start on or before the last day, its end,
-- or its start without an end or when the end is before the start, on or after the
-- first day; a row without a start is answered too, after the others), as in blank.list_rows.
DROP FUNCTION blank.list_timeline_rows(text, text, text[], jsonb, integer);
CREATE FUNCTION blank.list_timeline_rows(
    list_id text, first_day date, last_day date, scope text,
    search_words text[], filters jsonb, row_limit integer)
RETURNS TABLE (row_id text, start_day text, start_time text, end_day text, end_time text,
               name text, detail text, after_ids text[], row_key jsonb, open_kind text,
               open_key text, matching bigint)
LANGUAGE plpgsql STABLE SET search_path = pg_catalog
AS $$
DECLARE
    settings jsonb; timeline jsonb; start_col text; end_col text; after_col text;
    col_oid oid; col_type text; col_cat text; start_kind text; end_kind text;
    key_map jsonb; key_col text; name_col text; click_sheet text; click_key text;
    id_expr text; start_expr text; start_time_expr text; end_day_expr text; end_time_expr text;
    after_expr text; name_expr text; detail_expr text; open_expr text; key_expr text;
    row_key_expr text; where_sql text; order_sql text; touch_sql text; matched bigint;
BEGIN
    SELECT blank.list_settings(obj_description(c.oid, 'pg_class')) INTO settings
      FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
       AND c.relkind IN ('r', 'p', 'v', 'm');
    timeline := settings->'show_as'->'timeline';
    IF jsonb_typeof(timeline) IS DISTINCT FROM 'object' THEN RETURN; END IF;
    start_col := timeline->>'start';
    SELECT s.type_id, t.typname::text INTO col_oid, col_type
      FROM blank.list_shape(list_id) s JOIN pg_type t ON t.oid = s.type_id
     WHERE s.name = start_col;
    IF col_oid IS NULL OR col_type NOT IN ('date', 'timestamp', 'timestamptz') THEN RETURN; END IF;
    start_kind := col_type;
    end_col := nullif(timeline->>'end', '');
    IF end_col IS NOT NULL THEN
        SELECT s.type_id, t.typname::text INTO col_oid, col_type
          FROM blank.list_shape(list_id) s JOIN pg_type t ON t.oid = s.type_id
         WHERE s.name = end_col;
        IF col_oid IS NULL OR col_type NOT IN ('date', 'timestamp', 'timestamptz') THEN
            end_col := NULL;
        ELSE
            end_kind := col_type;
        END IF;
    END IF;
    after_col := nullif(timeline->>'after', '');
    IF after_col IS NOT NULL THEN
        SELECT s.type_id, t.typcategory::text INTO col_oid, col_cat
          FROM blank.list_shape(list_id) s JOIN pg_type t ON t.oid = s.type_id
         WHERE s.name = after_col;
        IF col_oid IS NULL THEN after_col := NULL; END IF;
    END IF;
    start_expr := format('to_char(t.%I::date, ''YYYY-MM-DD'')', start_col);
    start_time_expr := CASE WHEN start_kind = 'date' THEN 'NULL::text'
                            ELSE format('to_char(t.%I, ''FMHH12:MI am'')', start_col) END;
    IF end_col IS NULL THEN
        end_day_expr := 'NULL::text';
        end_time_expr := 'NULL::text';
    ELSE
        end_day_expr := format('to_char(t.%I::date, ''YYYY-MM-DD'')', end_col);
        end_time_expr := CASE WHEN end_kind = 'date' THEN 'NULL::text'
                              ELSE format('to_char(t.%I, ''FMHH12:MI am'')', end_col) END;
    END IF;
    key_map := blank.list_row_key_map(list_id);
    IF jsonb_typeof(key_map) = 'object'
       AND (SELECT count(*) FROM jsonb_object_keys(key_map)) = 1 THEN
        SELECT e.value #>> '{}' INTO key_col FROM jsonb_each(key_map) AS e LIMIT 1;
        id_expr := format('t.%I::text', key_col);
    ELSE
        id_expr := 'NULL::text';
    END IF;
    IF after_col IS NULL THEN
        after_expr := '''{}''::text[]';
    ELSIF col_cat = 'A' THEN
        after_expr := format('ARRAY(SELECT u.e::text FROM unnest(t.%1$I) WITH ORDINALITY AS u(e, ord) WHERE u.e IS NOT NULL ORDER BY u.ord)', after_col);
    ELSE
        after_expr := format('CASE WHEN t.%1$I IS NULL THEN ''{}''::text[] ELSE ARRAY[t.%1$I::text] END', after_col);
    END IF;
    name_col := nullif(timeline->>'name', '');
    IF name_col IS NULL THEN
        SELECT s.name INTO name_col FROM blank.list_shape(list_id) s
         WHERE s.shown ORDER BY s.place LIMIT 1;
    END IF;
    name_expr := format('coalesce(%s, %L)', coalesce(blank.list_cell_expr(list_id, name_col), 'NULL'), '');
    detail_expr := format('coalesce(%s, %L)',
                          coalesce(blank.list_cell_expr(list_id, nullif(timeline->>'detail', '')), 'NULL'), '');
    SELECT s.sheet, s.key_column INTO click_sheet, click_key
      FROM blank.list_shape(list_id) s
     WHERE s.shown AND s.category NOT IN ('N', 'D', 'B')
     ORDER BY s.place LIMIT 1;
    IF click_sheet IS NULL OR click_key IS NULL THEN
        open_expr := 'NULL::text';
        key_expr := 'NULL::text';
    ELSE
        open_expr := quote_literal(click_sheet);
        key_expr := format('t.%I::text', click_key);
    END IF;
    IF key_map IS NULL THEN
        row_key_expr := 'NULL::jsonb';
    ELSE
        SELECT format('jsonb_build_object(%s)',
                      string_agg(format('%L, t.%I', k.key, k.value #>> '{}'), ', ' ORDER BY k.key))
          INTO row_key_expr
          FROM jsonb_each(key_map) AS k;
    END IF;
    where_sql := blank.list_filter_where(list_id, filters)
                 || blank.list_search_where(list_id, search_words);
    IF first_day IS NOT NULL OR last_day IS NOT NULL THEN
        IF end_col IS NULL THEN
            touch_sql := format('t.%1$I::date', start_col);
        ELSE
            touch_sql := format(
                '(CASE WHEN t.%2$I IS NOT NULL AND t.%2$I::date >= t.%1$I::date THEN t.%2$I::date ELSE t.%1$I::date END)',
                start_col, end_col);
        END IF;
        where_sql := where_sql || CASE
            WHEN first_day IS NOT NULL AND last_day IS NOT NULL THEN
                format(' AND (t.%1$I IS NULL OR (t.%1$I::date <= $5::date AND %2$s >= $4::date))', start_col, touch_sql)
            WHEN first_day IS NOT NULL THEN
                format(' AND (t.%1$I IS NULL OR %2$s >= $4::date)', start_col, touch_sql)
            ELSE
                format(' AND (t.%1$I IS NULL OR t.%1$I::date <= $5::date)', start_col)
        END;
    END IF;
    order_sql := format(' ORDER BY t.%I NULLS LAST, t.blank_ord', start_col);
    EXECUTE format('SELECT count(*) FROM org.%I t%s', list_id, where_sql)
       INTO matched USING scope, filters, search_words, first_day, last_day;
    RETURN QUERY EXECUTE format(
        'SELECT %s AS row_id, %s AS start_day, %s AS start_time, %s AS end_day, '
        '%s AS end_time, %s AS name, %s AS detail, %s AS after_ids, %s AS row_key, '
        '%s AS open_kind, %s AS open_key, $6::bigint AS matching '
        'FROM (SELECT t.*, row_number() OVER () AS blank_ord FROM org.%I t) t%s%s LIMIT $7',
        id_expr, start_expr, start_time_expr, end_day_expr, end_time_expr, name_expr,
        detail_expr, after_expr, row_key_expr, open_expr, key_expr, list_id, where_sql, order_sql)
        USING scope, filters, search_words, first_day, last_day, matched, greatest(row_limit, 0);
END
$$;
REVOKE ALL ON FUNCTION blank.list_timeline_rows(text, date, date, text, text[], jsonb, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_timeline_rows(text, date, date, text, text[], jsonb, integer) TO org;
