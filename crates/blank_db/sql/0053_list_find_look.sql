-- One page of a list's rows with sorting, a search, filters and how many rows match in
-- all before the page is cut. It reads the same shown cells, keys and row key as
-- blank.list_rows. A search looks only at the columns the person sees: a column the
-- person hid is left out of it. Sorting and filtering still know every shown column.
--
-- sort_column must be a shown column, by its name. Empty values come last either way,
-- and rows that tie come in a steady order: the view's own columns break the tie.
-- search_words are matched in the shown text of the cells, without regard to capitals,
-- with every character meaning itself; every word must be found in some shown column.
-- filters is a list of objects with "column", "keep", "from" and "to". A filter's column
-- may also be the list's scope column. A range works only on a number, a day or a moment
-- column, and every value is bound.
-- Its own refusals carry their own codes so the server can give the person plain words:
--   BK201: the list has no such column
--   BK202: a range on a column that is not a number, a day or a moment
--   BK203: a range end that is not a value of the column's kind
CREATE OR REPLACE FUNCTION blank.find_list_rows(
    list_id text,
    row_limit integer,
    row_offset integer,
    scope text,
    sort_column text,
    sort_descending boolean,
    search_words text[],
    filters jsonb)
RETURNS TABLE (cells text[], keys text[], row_key jsonb, matching bigint)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    cell_exprs    text[];
    key_exprs     text[];
    cell_select   text;
    key_select    text;
    key_expr      text;
    row_key_map   jsonb;
    scope_column  text;
    shown_names   text[];
    shown_types   oid[];
    shown_cats    text[];
    all_columns   text[];
    conds         text[];
    where_sql     text;
    order_sql     text := '';
    sort_type     oid;
    sort_cat      text;
    sort_is_enum  boolean := false;
    sort_expr     text;
    tie_exprs     text[];
    tie_col       text;
    filter_count  integer;
    f             jsonb;
    f_col         text;
    f_type        oid;
    f_cat         text;
    f_from        text;
    f_to          text;
    col_idx       integer;
    wi            integer;
    fi            integer;
    j             integer;
    word_parts    text[];
    matched       bigint;
    look          jsonb;
    hidden_names  text[];
BEGIN
    SELECT array_agg(s.name ORDER BY s.place),
           array_agg(s.type_id ORDER BY s.place),
           array_agg(s.category ORDER BY s.place),
           array_agg(
               CASE
                   WHEN s.category IN ('N', 'D') AND jsonb_typeof(s.settings->'formats'->(s.name)) = 'string'
                       THEN format('to_char(t.%I, %L)', s.name, s.settings->'formats'->>(s.name))
                   WHEN s.category = 'N' AND s.type_id IN ('int2'::regtype, 'int4'::regtype, 'int8'::regtype)
                       THEN format('to_char(t.%I, ''FM999,999,999,999,999,990'')', s.name)
                   WHEN s.category = 'N'
                       THEN format('rtrim(to_char(t.%I, ''FM999,999,999,999,999,990.999999''), ''.'')', s.name)
                   WHEN s.type_id = 'date'::regtype
                       THEN format('to_char(t.%1$I, CASE WHEN date_part(''year'', t.%1$I) = date_part(''year'', current_date) THEN ''Mon FMDD'' ELSE ''Mon FMDD, YYYY'' END)', s.name)
                   WHEN s.type_id IN ('timestamp'::regtype, 'timestamptz'::regtype)
                       THEN format('to_char(t.%1$I, CASE WHEN date_part(''year'', t.%1$I) = date_part(''year'', current_date) THEN ''Mon FMDD, FMHH12:MI am'' ELSE ''Mon FMDD, YYYY'' END)', s.name)
                   ELSE format('t.%I::text', s.name)
               END ORDER BY s.place),
           array_agg(
               CASE WHEN s.key_column IS NULL THEN 'NULL' ELSE format('t.%I::text', s.key_column) END
               ORDER BY s.place)
      INTO shown_names, shown_types, shown_cats, cell_exprs, key_exprs
      FROM blank.list_shape(list_id) s
     WHERE s.shown;

    SELECT array_agg(s.name ORDER BY s.place) INTO all_columns
      FROM blank.list_shape(list_id) s;

    IF cell_exprs IS NULL THEN
        cell_select := 'ARRAY[]::text[]';
        key_select := 'ARRAY[]::text[]';
    ELSE
        cell_select := 'ARRAY[' || array_to_string(cell_exprs, ', ') || ']::text[]';
        key_select := 'ARRAY[' || array_to_string(key_exprs, ', ') || ']::text[]';
    END IF;

    row_key_map := blank.list_row_key_map(list_id);
    IF row_key_map IS NULL THEN
        key_expr := 'NULL::jsonb';
    ELSE
        SELECT format('jsonb_build_object(%s)',
                      string_agg(format('%L, t.%I', k.key, k.value #>> '{}'), ', ' ORDER BY k.key))
          INTO key_expr
          FROM jsonb_each(row_key_map) AS k;
    END IF;

    scope_column := blank.list_scope_column(list_id);

    -- The columns the person hid are left out of a search, which looks only at what the
    -- person sees.
    look := blank.list_look(list_id);
    SELECT coalesce(array_agg(h.value), ARRAY[]::text[])
      INTO hidden_names
      FROM jsonb_array_elements_text(
             CASE WHEN jsonb_typeof(look->'hidden') = 'array'
                  THEN look->'hidden' ELSE '[]'::jsonb END) AS h(value);

    -- These keep each bound parameter referenced even when no condition uses it.
    conds := ARRAY['($1::text IS NULL OR true)',
                   '($2::jsonb IS NULL OR true)',
                   '($3::text[] IS NULL OR true)'];

    IF scope IS NOT NULL AND scope_column IS NOT NULL THEN
        conds := conds || format('t.%I::text = $1', scope_column);
    END IF;

    IF sort_column IS NOT NULL THEN
        col_idx := array_position(shown_names, sort_column);
        IF col_idx IS NULL THEN
            RAISE EXCEPTION USING ERRCODE = 'BK201',
                MESSAGE = 'the list does not show that column';
        END IF;
        sort_type := shown_types[col_idx];
        sort_cat := shown_cats[col_idx];
        SELECT t.typtype = 'e' INTO sort_is_enum FROM pg_type t WHERE t.oid = sort_type;
        IF sort_cat = 'N'
           OR sort_type IN ('date'::regtype, 'timestamp'::regtype, 'timestamptz'::regtype,
                            'bool'::regtype)
           OR coalesce(sort_is_enum, false) THEN
            sort_expr := format('t.%I', sort_column);
        ELSE
            sort_expr := format('lower(t.%I::text)', sort_column);
        END IF;
        tie_exprs := ARRAY[]::text[];
        IF all_columns IS NOT NULL THEN
            FOREACH tie_col IN ARRAY all_columns LOOP
                tie_exprs := tie_exprs || format('t.%I::text ASC NULLS LAST', tie_col);
            END LOOP;
        END IF;
        order_sql := format(
            ' ORDER BY (coalesce(t.%1$I::text, '''') = '''') ASC, %2$s %3$s NULLS LAST',
            sort_column, sort_expr,
            CASE WHEN coalesce(sort_descending, false) THEN 'DESC' ELSE 'ASC' END);
        IF array_length(tie_exprs, 1) > 0 THEN
            order_sql := order_sql || ', ' || array_to_string(tie_exprs, ', ');
        END IF;
    END IF;

    filter_count := CASE WHEN jsonb_typeof(filters) = 'array'
                         THEN jsonb_array_length(filters) ELSE 0 END;
    IF filter_count > 0 THEN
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
                IF f_cat = 'N' THEN
                    IF f_from IS NOT NULL THEN
                        BEGIN
                            PERFORM (f_from)::numeric;
                        EXCEPTION WHEN others THEN
                            RAISE EXCEPTION USING ERRCODE = 'BK203',
                                MESSAGE = 'not a value of this column';
                        END;
                        conds := conds || format(
                            't.%1$I >= (($2->%2$s->>''from'')::numeric)', f_col, fi);
                    END IF;
                    IF f_to IS NOT NULL THEN
                        BEGIN
                            PERFORM (f_to)::numeric;
                        EXCEPTION WHEN others THEN
                            RAISE EXCEPTION USING ERRCODE = 'BK203',
                                MESSAGE = 'not a value of this column';
                        END;
                        conds := conds || format(
                            't.%1$I <= (($2->%2$s->>''to'')::numeric)', f_col, fi);
                    END IF;
                ELSIF f_type = 'date'::regtype THEN
                    IF f_from IS NOT NULL THEN
                        BEGIN
                            PERFORM (f_from)::date;
                        EXCEPTION WHEN others THEN
                            RAISE EXCEPTION USING ERRCODE = 'BK203',
                                MESSAGE = 'not a value of this column';
                        END;
                        conds := conds || format(
                            't.%1$I >= (($2->%2$s->>''from'')::date)', f_col, fi);
                    END IF;
                    IF f_to IS NOT NULL THEN
                        BEGIN
                            PERFORM (f_to)::date;
                        EXCEPTION WHEN others THEN
                            RAISE EXCEPTION USING ERRCODE = 'BK203',
                                MESSAGE = 'not a value of this column';
                        END;
                        conds := conds || format(
                            't.%1$I <= (($2->%2$s->>''to'')::date)', f_col, fi);
                    END IF;
                ELSIF f_type IN ('timestamp'::regtype, 'timestamptz'::regtype) THEN
                    IF f_type = 'timestamp'::regtype THEN
                        IF f_from IS NOT NULL THEN
                            BEGIN
                                PERFORM (f_from)::timestamp;
                            EXCEPTION WHEN others THEN
                                RAISE EXCEPTION USING ERRCODE = 'BK203',
                                    MESSAGE = 'not a value of this column';
                            END;
                            conds := conds || format(
                                't.%1$I >= (($2->%2$s->>''from'')::timestamp)', f_col, fi);
                        END IF;
                        IF f_to IS NOT NULL THEN
                            BEGIN
                                PERFORM (f_to)::timestamp;
                            EXCEPTION WHEN others THEN
                                RAISE EXCEPTION USING ERRCODE = 'BK203',
                                    MESSAGE = 'not a value of this column';
                            END;
                            conds := conds || format(
                                't.%1$I <= (($2->%2$s->>''to'')::timestamp)', f_col, fi);
                        END IF;
                    ELSE
                        IF f_from IS NOT NULL THEN
                            BEGIN
                                PERFORM (f_from)::timestamptz;
                            EXCEPTION WHEN others THEN
                                RAISE EXCEPTION USING ERRCODE = 'BK203',
                                    MESSAGE = 'not a value of this column';
                            END;
                            conds := conds || format(
                                't.%1$I >= (($2->%2$s->>''from'')::timestamptz)', f_col, fi);
                        END IF;
                        IF f_to IS NOT NULL THEN
                            BEGIN
                                PERFORM (f_to)::timestamptz;
                            EXCEPTION WHEN others THEN
                                RAISE EXCEPTION USING ERRCODE = 'BK203',
                                    MESSAGE = 'not a value of this column';
                            END;
                            conds := conds || format(
                                't.%1$I <= (($2->%2$s->>''to'')::timestamptz)', f_col, fi);
                        END IF;
                    END IF;
                ELSE
                    RAISE EXCEPTION USING ERRCODE = 'BK202',
                        MESSAGE = 'a range cannot filter this column';
                END IF;
            END IF;
        END LOOP;
    END IF;

    IF search_words IS NOT NULL AND array_length(search_words, 1) > 0 THEN
        FOR wi IN 1 .. array_length(search_words, 1) LOOP
            IF coalesce(search_words[wi], '') <> '' THEN
                word_parts := ARRAY[]::text[];
                IF cell_exprs IS NOT NULL THEN
                    FOR j IN 1 .. array_length(cell_exprs, 1) LOOP
                        IF shown_names[j] = ANY (hidden_names) THEN
                            CONTINUE;
                        END IF;
                        word_parts := array_append(word_parts, format(
                            'strpos(lower(coalesce(%s, '''')), lower(($3::text[])[%s])) > 0',
                            cell_exprs[j], wi));
                    END LOOP;
                END IF;
                IF array_length(word_parts, 1) IS NULL THEN
                    conds := array_append(conds, 'false');
                ELSE
                    conds := array_append(conds, '(' || array_to_string(word_parts, ' OR ') || ')');
                END IF;
            END IF;
        END LOOP;
    END IF;

    where_sql := ' WHERE ' || array_to_string(conds, ' AND ');

    EXECUTE format('SELECT count(*) FROM org.%I t%s', list_id, where_sql)
       INTO matched
       USING scope, filters, search_words;

    RETURN QUERY EXECUTE format(
        'SELECT r.cells, r.keys, r.row_key, $6::bigint AS matching '
        'FROM (SELECT 1) AS one '
        'LEFT JOIN LATERAL ('
        '    SELECT %s AS cells, %s AS keys, %s AS row_key '
        '      FROM org.%I t%s%s '
        '     LIMIT $4 OFFSET $5'
        ') r ON true',
        cell_select, key_select, key_expr, list_id, where_sql, order_sql)
        USING scope, filters, search_words, greatest(row_limit, 0), greatest(row_offset, 0),
              matched;
END
$$;

REVOKE ALL ON FUNCTION blank.find_list_rows(text, integer, integer, text, text, boolean,
                                            text[], jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.find_list_rows(text, integer, integer, text, text, boolean,
                                               text[], jsonb) TO org;
