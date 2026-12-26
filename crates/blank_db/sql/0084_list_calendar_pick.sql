-- One calendar's items: each filtered row whose days from its day through its end
-- include a day from first_day to last_day, both included, with its day and end as
-- YYYY-MM-DD, their times of day and minutes after midnight, the display text of its
-- name and detail columns, its row key and the sheet a click opens, as in
-- blank.list_rows. Columns are read whatever the person's look shows or hides.
-- `matching` is how many rows matched in all.

DROP FUNCTION blank.list_calendar_rows(text, date, date, text, text[], jsonb, integer);
CREATE OR REPLACE FUNCTION blank.list_calendar_rows(
    list_id text,
    first_day date,
    last_day date,
    scope text,
    search_words text[],
    filters jsonb,
    row_limit integer)
RETURNS TABLE (day text, time_text text, minute integer, end_day text, end_time text,
               end_minute integer, name text, detail text, row_key jsonb,
               open_kind text, open_key text, matching bigint)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    settings jsonb; calendar jsonb; day_col text; day_type oid; day_type_name text;
    end_col text; end_type oid; end_type_name text; end_valid text;
    name_col text; click_sheet text; click_key text; day_expr text; time_expr text;
    minute_expr text; end_day_expr text; end_time_expr text; end_minute_expr text;
    name_expr text; detail_expr text; open_expr text; key_expr text; row_key_expr text;
    row_key_map jsonb; where_sql text;
BEGIN
    SELECT blank.list_settings(obj_description(c.oid, 'pg_class'))
      INTO settings
      FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
       AND c.relkind IN ('r', 'p', 'v', 'm');
    calendar := settings->'show_as'->'calendar';
    IF jsonb_typeof(calendar) IS DISTINCT FROM 'object' THEN
        RETURN;
    END IF;
    day_col := calendar->>'day';
    IF day_col IS NULL OR day_col = '' THEN
        RETURN;
    END IF;
    SELECT s.type_id, t.typname::text INTO day_type, day_type_name
      FROM blank.list_shape(list_id) s
      JOIN pg_type t ON t.oid = s.type_id
     WHERE s.name = day_col;
    IF day_type IS NULL OR day_type_name NOT IN ('date', 'timestamp', 'timestamptz') THEN
        RETURN;
    END IF;

    end_col := nullif(calendar->>'end', '');
    IF end_col IS NOT NULL THEN
        SELECT s.type_id, t.typname::text INTO end_type, end_type_name
          FROM blank.list_shape(list_id) s
          JOIN pg_type t ON t.oid = s.type_id
         WHERE s.name = end_col;
        IF end_type IS NULL OR end_type_name NOT IN ('date', 'timestamp', 'timestamptz') THEN
            end_col := NULL;
        END IF;
    END IF;

    day_expr := format('to_char(t.%I::date, ''YYYY-MM-DD'')', day_col);
    time_expr := CASE WHEN day_type_name = 'date' THEN 'NULL::text'
                      ELSE format('to_char(t.%I, ''FMHH12:MI am'')', day_col) END;
    minute_expr := CASE WHEN day_type_name = 'date' THEN 'NULL::integer'
                        ELSE format('(extract(hour from t.%1$I) * 60 + extract(minute from t.%1$I))::integer', day_col) END;
    IF end_col IS NULL THEN
        end_day_expr := 'NULL::text';
        end_time_expr := 'NULL::text';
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
        SELECT s.name INTO name_col
          FROM blank.list_shape(list_id) s
         WHERE s.shown
         ORDER BY s.place
         LIMIT 1;
    END IF;
    name_expr := format('coalesce(%s, %L)',
                        coalesce(blank.list_cell_expr(list_id, name_col), 'NULL'), '');
    detail_expr := format('coalesce(%s, %L)',
                          coalesce(blank.list_cell_expr(list_id, nullif(calendar->>'detail', '')), 'NULL'), '');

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
        row_key_expr := 'NULL::jsonb';
    ELSE
        SELECT format('jsonb_build_object(%s)',
                      string_agg(format('%L, t.%I', k.key, k.value #>> '{}'), ', ' ORDER BY k.key))
          INTO row_key_expr
          FROM jsonb_each(row_key_map) AS k;
    END IF;

    where_sql := blank.list_filter_where(list_id, filters)
                 || blank.list_search_where(list_id, search_words)
                 || CASE WHEN end_col IS NULL
                         THEN format(' AND t.%1$I::date >= $4::date AND t.%1$I::date <= $5::date', day_col)
                         ELSE format(' AND t.%1$I::date <= $5::date AND (CASE WHEN t.%2$I IS NOT NULL AND t.%2$I::date >= t.%1$I::date THEN t.%2$I::date ELSE t.%1$I::date END) >= $4::date', day_col, end_col)
                    END;
    RETURN QUERY EXECUTE format(
        'WITH matched AS MATERIALIZED (SELECT * FROM org.%I t%s), '
        'counted AS (SELECT count(*) AS n FROM matched) '
        'SELECT r.day, r.time_text, r.minute, r.end_day, r.end_time, r.end_minute, '
        'r.name, r.detail, r.row_key, r.open_kind, r.open_key, c.n::bigint AS matching '
        'FROM counted c JOIN LATERAL ('
        '  SELECT %s AS day, %s AS time_text, %s AS minute, %s AS end_day, %s AS end_time, '
        '         %s AS end_minute, %s AS name, %s AS detail, %s AS row_key, %s AS open_kind, '
        '         %s AS open_key '
        '  FROM (SELECT * FROM matched t LIMIT $6) t'
        ') r ON true',
        list_id, where_sql, day_expr, time_expr, minute_expr, end_day_expr, end_time_expr,
        end_minute_expr, name_expr, detail_expr, row_key_expr, open_expr, key_expr)
        USING scope, filters, search_words, first_day, last_day, greatest(row_limit, 0);
END
$$;

REVOKE ALL ON FUNCTION blank.list_calendar_rows(text, date, date, text, text[], jsonb, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_calendar_rows(text, date, date, text, text[], jsonb, integer) TO org;
