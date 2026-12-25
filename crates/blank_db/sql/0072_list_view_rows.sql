-- The SQL text that reads one column of a list as text made ready to read, the way
-- blank.list_rows reads a shown cell. NULL when the list has no such column the person
-- may read.
CREATE FUNCTION blank.list_cell_expr(list_id text, column_name text) RETURNS text
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT CASE
        WHEN s.category IN ('N', 'D')
             AND jsonb_typeof(s.settings->'formats'->(s.name)) = 'string'
            THEN format('to_char(t.%I, %L)', s.name, s.settings->'formats'->>(s.name))
        WHEN s.category = 'N'
             AND s.type_id IN ('int2'::regtype, 'int4'::regtype, 'int8'::regtype)
            THEN format('to_char(t.%I, ''FM999,999,999,999,999,990'')', s.name)
        WHEN s.category = 'N'
            THEN format('rtrim(to_char(t.%I, ''FM999,999,999,999,999,990.999999''), ''.'')', s.name)
        WHEN s.type_id = 'date'::regtype
            THEN format('to_char(t.%1$I, CASE WHEN date_part(''year'', t.%1$I) = date_part(''year'', current_date) THEN ''Mon FMDD'' ELSE ''Mon FMDD, YYYY'' END)', s.name)
        WHEN s.type_id IN ('timestamp'::regtype, 'timestamptz'::regtype)
            THEN format('to_char(t.%1$I, CASE WHEN date_part(''year'', t.%1$I) = date_part(''year'', current_date) THEN ''Mon FMDD, FMHH12:MI am'' ELSE ''Mon FMDD, YYYY'' END)', s.name)
        ELSE format('t.%I::text', s.name)
    END
      FROM blank.list_shape(list_id) s
     WHERE s.name = column_name
$$;

REVOKE ALL ON FUNCTION blank.list_cell_expr(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_cell_expr(text, text) TO org;

-- The WHERE text a list's board or calendar reads rows narrowed by: $1 is the process,
-- $2 the filters and $3 the search words. A filter's column is a shown column or the
-- scope column, as in blank.find_list_rows.
CREATE FUNCTION blank.list_filter_where(list_id text, filters jsonb) RETURNS text
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    shown_names text[]; shown_types oid[]; shown_cats text[]; cell_exprs text[];
    scope_column text; conds text[]; filter_count integer; f jsonb; f_col text;
    f_type oid; f_cat text; f_from text; f_to text; col_idx integer; fi integer;
    side integer; endpoint text; cast_name text; op text; key_name text;
BEGIN
    SELECT array_agg(s.name ORDER BY s.place),
           array_agg(s.type_id ORDER BY s.place),
           array_agg(s.category ORDER BY s.place),
           array_agg(blank.list_cell_expr(list_id, s.name) ORDER BY s.place)
      INTO shown_names, shown_types, shown_cats, cell_exprs
      FROM blank.list_shape(list_id) s
     WHERE s.shown;

    scope_column := blank.list_scope_column(list_id);
    conds := ARRAY['($1::text IS NULL OR true)',
                   '($2::jsonb IS NULL OR true)',
                   '($3::text[] IS NULL OR true)'];
    IF scope_column IS NOT NULL THEN
        conds := conds || format('($1::text IS NULL OR t.%I::text = $1)', scope_column);
    END IF;

    filter_count := CASE WHEN jsonb_typeof(filters) = 'array'
                         THEN jsonb_array_length(filters) ELSE 0 END;
    FOR fi IN 0 .. filter_count - 1 LOOP
        f := filters->fi;
        IF jsonb_typeof(f) <> 'object' THEN
            RAISE EXCEPTION USING ERRCODE = 'BK201',
                MESSAGE = 'the list has no such column';
        END IF;
        f_col := f->>'column';
        col_idx := array_position(shown_names, f_col);
        IF col_idx IS NOT NULL THEN
            f_type := shown_types[col_idx];
            f_cat := shown_cats[col_idx];
        ELSIF f_col IS NOT NULL AND scope_column IS NOT NULL AND f_col = scope_column THEN
            SELECT s.type_id, s.category INTO f_type, f_cat
              FROM blank.list_shape(list_id) s
             WHERE s.name = f_col
             LIMIT 1;
            IF f_type IS NULL THEN
                RAISE EXCEPTION USING ERRCODE = 'BK201',
                    MESSAGE = 'the list has no such column';
            END IF;
        ELSE
            RAISE EXCEPTION USING ERRCODE = 'BK201',
                MESSAGE = 'the list has no such column';
        END IF;

        IF jsonb_typeof(f->'keep') = 'array' AND jsonb_array_length(f->'keep') > 0 THEN
            conds := conds || format(
                'coalesce(t.%1$I::text, '''') = ANY (ARRAY(SELECT jsonb_array_elements_text($2->%2$s->''keep'')))',
                f_col, fi);
        END IF;

        f_from := CASE WHEN jsonb_typeof(f->'from') = 'string' THEN f->>'from' END;
        f_to := CASE WHEN jsonb_typeof(f->'to') = 'string' THEN f->>'to' END;
        IF f_from IS NOT NULL OR f_to IS NOT NULL THEN
            cast_name := CASE
                WHEN f_cat = 'N' THEN 'numeric'
                WHEN f_type = 'date'::regtype THEN 'date'
                WHEN f_type = 'timestamp'::regtype THEN 'timestamp'
                WHEN f_type = 'timestamptz'::regtype THEN 'timestamptz'
            END;
            IF cast_name IS NULL THEN
                RAISE EXCEPTION USING ERRCODE = 'BK202',
                    MESSAGE = 'a range cannot filter this column';
            END IF;
            FOR side IN 1 .. 2 LOOP
                endpoint := CASE side WHEN 1 THEN f_from ELSE f_to END;
                CONTINUE WHEN endpoint IS NULL;
                BEGIN
                    EXECUTE format('SELECT $1::%s', cast_name) USING endpoint;
                EXCEPTION WHEN others THEN
                    RAISE EXCEPTION USING ERRCODE = 'BK203',
                        MESSAGE = 'not a value of this column';
                END;
                op := CASE side WHEN 1 THEN '>=' ELSE '<=' END;
                key_name := CASE side WHEN 1 THEN 'from' ELSE 'to' END;
                conds := conds || format(
                    't.%1$I %3$s (($2->%2$s->>%4$L)::%5$s)',
                    f_col, fi, op, key_name, cast_name);
            END LOOP;
        END IF;
    END LOOP;

    RETURN ' WHERE ' || array_to_string(conds, ' AND ');
END
$$;

REVOKE ALL ON FUNCTION blank.list_filter_where(text, jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_filter_where(text, jsonb) TO org;

-- The search text a board or calendar adds to its WHERE: $3 holds the search words. A
-- search looks at the shown columns the person did not hide, as in blank.find_list_rows.
CREATE FUNCTION blank.list_search_where(list_id text, search_words text[]) RETURNS text
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    shown_names text[]; cell_exprs text[]; hidden_names text[]; look jsonb;
    conds text[]; wi integer; j integer; parts text[];
BEGIN
    IF search_words IS NULL OR array_length(search_words, 1) IS NULL THEN
        RETURN '';
    END IF;
    SELECT array_agg(s.name ORDER BY s.place),
           array_agg(blank.list_cell_expr(list_id, s.name) ORDER BY s.place)
      INTO shown_names, cell_exprs
      FROM blank.list_shape(list_id) s
     WHERE s.shown;
    look := blank.list_look(list_id);
    SELECT coalesce(array_agg(h.value), ARRAY[]::text[])
      INTO hidden_names
      FROM jsonb_array_elements_text(
             CASE WHEN jsonb_typeof(look->'hidden') = 'array'
                  THEN look->'hidden' ELSE '[]'::jsonb END) AS h(value);

    FOR wi IN 1 .. array_length(search_words, 1) LOOP
        IF coalesce(search_words[wi], '') <> '' THEN
            parts := ARRAY[]::text[];
            IF cell_exprs IS NOT NULL THEN
                FOR j IN 1 .. array_length(cell_exprs, 1) LOOP
                    CONTINUE WHEN shown_names[j] = ANY (hidden_names);
                    parts := array_append(parts, format(
                        'strpos(lower(coalesce(%s, '''')), lower(($3::text[])[%s])) > 0',
                        cell_exprs[j], wi));
                END LOOP;
            END IF;
            conds := array_append(conds, CASE
                WHEN array_length(parts, 1) IS NULL THEN 'false'
                ELSE '(' || array_to_string(parts, ' OR ') || ')' END);
        END IF;
    END LOOP;
    IF array_length(conds, 1) IS NULL THEN
        RETURN '';
    END IF;
    RETURN ' AND ' || array_to_string(conds, ' AND ');
END
$$;

REVOKE ALL ON FUNCTION blank.list_search_where(text, text[]) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_search_where(text, text[]) TO org;

-- One board's rows: each filtered row with its "by" value, the display text of the
-- board's name, detail and amount columns, its row key and the sheet a click opens, as
-- in blank.list_rows. Columns are found among every readable column, whatever the
-- person's look shows or hides. `matching` is how many rows matched in all.
CREATE FUNCTION blank.list_board_rows(
    list_id text,
    scope text,
    search_words text[],
    filters jsonb,
    row_limit integer)
RETURNS TABLE (by_value text, name text, detail text, amount text, row_key jsonb,
               open_kind text, open_key text, matching bigint)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    settings jsonb; board jsonb; by_col text; name_col text; detail_col text;
    amount_col text; click_sheet text; click_key text; by_expr text; name_expr text;
    detail_expr text; amount_expr text; open_expr text; key_expr text; row_key_expr text;
    row_key_map jsonb; where_sql text; matched bigint;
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
        row_key_expr := 'NULL::jsonb';
    ELSE
        SELECT format('jsonb_build_object(%s)',
                      string_agg(format('%L, t.%I', k.key, k.value #>> '{}'), ', ' ORDER BY k.key))
          INTO row_key_expr
          FROM jsonb_each(row_key_map) AS k;
    END IF;

    where_sql := blank.list_filter_where(list_id, filters)
                 || blank.list_search_where(list_id, search_words);
    EXECUTE format('SELECT count(*) FROM org.%I t%s', list_id, where_sql)
       INTO matched USING scope, filters, search_words;
    RETURN QUERY EXECUTE format(
        'SELECT %s AS by_value, %s AS name, %s AS detail, %s AS amount, '
        '%s AS row_key, %s AS open_kind, %s AS open_key, $4::bigint AS matching '
        'FROM org.%I t%s LIMIT $5',
        format('nullif(%s, %L)', by_expr, ''), name_expr, detail_expr, amount_expr,
        row_key_expr, open_expr, key_expr, list_id, where_sql)
        USING scope, filters, search_words, matched, greatest(row_limit, 0);
END
$$;

REVOKE ALL ON FUNCTION blank.list_board_rows(text, text, text[], jsonb, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_board_rows(text, text, text[], jsonb, integer) TO org;

-- One calendar's items: each filtered row whose day falls from first_day to last_day,
-- both included, with its day as YYYY-MM-DD, the time of day when the column holds one,
-- the display text of its name and detail columns, its row key and the sheet a click
-- opens, as in blank.list_rows. Columns are read whatever the person's look shows or
-- hides. `matching` is how many rows matched in all.
CREATE FUNCTION blank.list_calendar_rows(
    list_id text,
    first_day date,
    last_day date,
    scope text,
    search_words text[],
    filters jsonb,
    row_limit integer)
RETURNS TABLE (day text, time_text text, name text, detail text, row_key jsonb,
               open_kind text, open_key text, matching bigint)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    settings jsonb; calendar jsonb; day_col text; day_type oid; day_type_name text;
    name_col text; click_sheet text; click_key text; day_expr text; time_expr text;
    name_expr text; detail_expr text; open_expr text; key_expr text; row_key_expr text;
    row_key_map jsonb; where_sql text; matched bigint;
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

    day_expr := format('to_char(t.%I::date, ''YYYY-MM-DD'')', day_col);
    time_expr := CASE WHEN day_type_name = 'date' THEN 'NULL::text'
                      ELSE format('to_char(t.%I, ''FMHH12:MI am'')', day_col) END;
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
                 || format(' AND t.%1$I::date >= $4::date AND t.%1$I::date <= $5::date',
                           day_col, day_col);
    EXECUTE format('SELECT count(*) FROM org.%I t%s', list_id, where_sql)
       INTO matched USING scope, filters, search_words, first_day, last_day;
    RETURN QUERY EXECUTE format(
        'SELECT %s AS day, %s AS time_text, %s AS name, %s AS detail, '
        '%s AS row_key, %s AS open_kind, %s AS open_key, $6::bigint AS matching '
        'FROM org.%I t%s LIMIT $7',
        day_expr, time_expr, name_expr, detail_expr, row_key_expr, open_expr, key_expr,
        list_id, where_sql)
        USING scope, filters, search_words, first_day, last_day, matched, greatest(row_limit, 0);
END
$$;

REVOKE ALL ON FUNCTION blank.list_calendar_rows(text, date, date, text, text[], jsonb, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_calendar_rows(text, date, date, text, text[], jsonb, integer) TO org;
