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
