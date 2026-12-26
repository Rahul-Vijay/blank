-- One list calendar's items for a span of days: for each day that holds rows, how many
-- rows cover it and its first items in the calendar's order (rows without a time first,
-- then earlier times first, ties in the list's order), with each item's day and end as
-- YYYY-MM-DD, their times of day and minutes after midnight, the display text of its
-- name and detail columns, its row key and the sheet a click opens, as in
-- blank.list_rows. `day_limits` maps YYYY-MM-DD to how many items to give for that day;
-- a day not named gives 8. `include_keys` are row keys to keep among their day's items
-- even beyond that count. `item_offset` skips that many of each day's items.

DROP FUNCTION IF EXISTS blank.list_calendar_days(text, date, date, text, text[], jsonb, jsonb, jsonb, integer);
CREATE FUNCTION blank.list_calendar_days(
    list_id text, first_day date, last_day date, scope text, search_words text[],
    filters jsonb, day_limits jsonb, include_keys jsonb, item_offset integer)
RETURNS TABLE (view_day text, day text, time_text text, minute integer, end_day text,
               end_time text, end_minute integer, name text, detail text, row_key jsonb,
               open_kind text, open_key text, day_total bigint)
LANGUAGE plpgsql STABLE SET search_path = pg_catalog
AS $$
DECLARE
    settings jsonb; calendar jsonb; day_col text; day_type_name text; end_col text;
    end_type_name text; end_valid text; name_col text; click_sheet text; click_key text;
    day_expr text; time_expr text; minute_expr text; end_day_expr text; end_time_expr text;
    end_minute_expr text; name_expr text; detail_expr text; open_expr text; key_expr text;
    row_key_expr text; row_key_map jsonb; where_sql text; order_sql text; include_sql text;
BEGIN
    SELECT blank.list_settings(obj_description(c.oid, 'pg_class')) INTO settings
      FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
       AND c.relkind IN ('r', 'p', 'v', 'm');
    calendar := settings->'show_as'->'calendar';
    IF jsonb_typeof(calendar) IS DISTINCT FROM 'object' THEN RETURN; END IF;
    day_col := calendar->>'day';
    IF day_col IS NULL OR day_col = '' THEN RETURN; END IF;
    SELECT t.typname::text INTO day_type_name
      FROM blank.list_shape(list_id) s JOIN pg_type t ON t.oid = s.type_id
     WHERE s.name = day_col;
    IF day_type_name IS NULL OR day_type_name NOT IN ('date', 'timestamp', 'timestamptz') THEN
        RETURN;
    END IF;
    end_col := nullif(calendar->>'end', '');
    IF end_col IS NOT NULL THEN
        SELECT t.typname::text INTO end_type_name
          FROM blank.list_shape(list_id) s JOIN pg_type t ON t.oid = s.type_id
         WHERE s.name = end_col;
        IF end_type_name IS NULL OR end_type_name NOT IN ('date', 'timestamp', 'timestamptz') THEN
            end_col := NULL;
        END IF;
    END IF;
    day_expr := format('to_char(t.%I::date, ''YYYY-MM-DD'')', day_col);
    time_expr := CASE WHEN day_type_name = 'date' THEN 'NULL::text'
                      ELSE format('to_char(t.%I, ''FMHH12:MI am'')', day_col) END;
    minute_expr := CASE WHEN day_type_name = 'date' THEN 'NULL::integer'
                        ELSE format('(extract(hour from t.%1$I) * 60 + extract(minute from t.%1$I))::integer', day_col) END;
    IF end_col IS NULL THEN
        end_day_expr := 'NULL::text'; end_time_expr := 'NULL::text';
        end_minute_expr := 'NULL::integer';
    ELSE
        end_valid := format('t.%1$I IS NOT NULL AND t.%1$I::date >= t.%2$I::date', end_col, day_col);
        end_day_expr := format('CASE WHEN %s THEN to_char(t.%I::date, ''YYYY-MM-DD'') END', end_valid, end_col);
        end_time_expr := CASE WHEN end_type_name = 'date' THEN 'NULL::text'
                              ELSE format('CASE WHEN %s THEN to_char(t.%I, ''FMHH12:MI am'') END', end_valid, end_col) END;
        end_minute_expr := CASE WHEN end_type_name = 'date' THEN 'NULL::integer'
                                ELSE format('CASE WHEN %s THEN (extract(hour from t.%I) * 60 + extract(minute from t.%I))::integer END', end_valid, end_col, end_col) END;
    END IF;
    name_col := nullif(calendar->>'name', '');
    IF name_col IS NULL THEN
        SELECT s.name INTO name_col FROM blank.list_shape(list_id) s
         WHERE s.shown ORDER BY s.place LIMIT 1;
    END IF;
    name_expr := format('coalesce(%s, %L)',
                        coalesce(blank.list_cell_expr(list_id, name_col), 'NULL'), '');
    detail_expr := format('coalesce(%s, %L)',
                          coalesce(blank.list_cell_expr(list_id, nullif(calendar->>'detail', '')), 'NULL'), '');
    SELECT s.sheet, s.key_column INTO click_sheet, click_key
      FROM blank.list_shape(list_id) s
     WHERE s.shown AND s.category NOT IN ('N', 'D', 'B')
     ORDER BY s.place LIMIT 1;
    IF click_sheet IS NULL OR click_key IS NULL THEN
        open_expr := 'NULL::text'; key_expr := 'NULL::text';
    ELSE
        open_expr := quote_literal(click_sheet);
        key_expr := format('t.%I::text', click_key);
    END IF;
    row_key_map := blank.list_row_key_map(list_id);
    IF row_key_map IS NULL THEN row_key_expr := 'NULL::jsonb';
    ELSE
        SELECT format('jsonb_build_object(%s)',
                      string_agg(format('%L, t.%I', k.key, k.value #>> '{}'), ', ' ORDER BY k.key))
          INTO row_key_expr FROM jsonb_each(row_key_map) AS k;
    END IF;
    where_sql := blank.list_filter_where(list_id, filters)
                 || blank.list_search_where(list_id, search_words)
                 || CASE WHEN end_col IS NULL
                    THEN format(' AND t.%1$I::date >= $4::date AND t.%1$I::date <= $5::date', day_col)
                    ELSE format(' AND t.%1$I::date <= $5::date AND (CASE WHEN t.%2$I IS NOT NULL AND t.%2$I::date >= t.%1$I::date THEN t.%2$I::date ELSE t.%1$I::date END) >= $4::date', day_col, end_col)
                    END;
    order_sql := CASE WHEN day_type_name = 'date' THEN '0, 0, t.blank_ord'
        ELSE format('(CASE WHEN t.%1$I IS NULL THEN 0 ELSE 1 END), coalesce(extract(hour from t.%1$I) * 60 + extract(minute from t.%1$I), 0), t.blank_ord', day_col) END;
    include_sql := CASE WHEN jsonb_typeof(include_keys) = 'array'
                         AND jsonb_array_length(include_keys) > 0
        THEN format('(r.blank_rk) IN (SELECT jsonb_array_elements($7::jsonb))')
        ELSE 'false' END;
    RETURN QUERY EXECUTE format(
        'WITH matched AS MATERIALIZED ('
        ' SELECT t.*, row_number() OVER () AS blank_ord,'
        '  t.%1$I::date AS blank_start,'
        '  CASE WHEN %2$s THEN t.%3$I::date ELSE t.%1$I::date END AS blank_end'
        '  FROM org.%4$I t%5$s),'
        ' covered AS ('
        '  SELECT t.*, (greatest(t.blank_start, $4::date) + g.i) AS view_day, (%6$s) AS blank_rk'
        '  FROM matched t CROSS JOIN LATERAL generate_series(0,'
        '   (least(t.blank_end, $5::date) - greatest(t.blank_start, $4::date))::int) AS g(i)),'
        ' ranked AS (SELECT t.*, count(*) OVER (PARTITION BY t.view_day) AS day_total,'
        '   row_number() OVER (PARTITION BY t.view_day ORDER BY %7$s) AS rn FROM covered t),'
        ' picked AS (SELECT r.* FROM ranked r WHERE (r.rn > greatest($8, 0) AND r.rn <='
        '   greatest($8, 0) + coalesce(($6::jsonb ->> to_char(r.view_day, ''YYYY-MM-DD''))::int, 8))'
        '   OR %8$s)'
        ' SELECT to_char(t.view_day, ''YYYY-MM-DD''), %9$s, %10$s, %11$s, %12$s, %13$s, %14$s,'
        '  %15$s, %16$s, %17$s, %18$s, %19$s, t.day_total'
        ' FROM picked t ORDER BY t.view_day, t.rn',
        day_col,
        CASE WHEN end_col IS NULL THEN 'false'
             ELSE format('t.%1$I IS NOT NULL AND t.%1$I::date >= t.%2$I::date', end_col, day_col) END,
        coalesce(end_col, day_col), list_id, where_sql,
        coalesce(row_key_expr, 'NULL::jsonb'), order_sql, include_sql,
        day_expr, time_expr, minute_expr, end_day_expr, end_time_expr, end_minute_expr,
        name_expr, detail_expr, row_key_expr, coalesce(open_expr, 'NULL::text'),
        coalesce(key_expr, 'NULL::text'))
        USING scope, filters, search_words, first_day, last_day, day_limits, include_keys,
              greatest(item_offset, 0);
END
$$;
REVOKE ALL ON FUNCTION blank.list_calendar_days(text, date, date, text, text[], jsonb, jsonb, jsonb, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_calendar_days(text, date, date, text, text[], jsonb, jsonb, jsonb, integer) TO org;
