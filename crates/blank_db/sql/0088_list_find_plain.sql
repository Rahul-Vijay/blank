-- One page of a list's rows with sorting, a search, filters and how many rows match in
-- all. A search reads only shown columns the person did not hide. Cells are made ready
-- to read only for rows on the page, a search or a filter reads the list once, and a
-- sorted page in the second half is read from the end and turned round. Empty values
-- come last; ties break by the view's own columns. Refusals: BK201 no such column,
-- BK202 not a range column, BK203 not a value of its kind.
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
    parts         record;
    col_idx       integer;
    sort_type     oid;
    sort_cat      text;
    sort_expr     text;
    direct_sort   boolean;
    drop_empty    boolean;
    direction     text;
    other_dir     text;
    tie_sql       text;
    rev_tie_sql   text;
    order_sql     text := '';
    rev_order_sql text := '';
    where_sql     text;
    narrowed      boolean;
    reverse       boolean;
    plain_query   text;
    plain_order   text;
    limit_rows    integer := greatest(row_limit, 0);
    offset_rows   integer := greatest(row_offset, 0);
    rev_limit     integer;
    rev_offset    integer;
    matched       bigint;
BEGIN
    SELECT * INTO parts FROM blank.list_row_sql(list_id);

    IF sort_column IS NOT NULL THEN
        col_idx := array_position(parts.shown_names, sort_column);
        IF col_idx IS NULL THEN
            RAISE EXCEPTION USING ERRCODE = 'BK201',
                MESSAGE = 'the list does not show that column';
        END IF;
        sort_type := parts.shown_types[col_idx];
        sort_cat := parts.shown_cats[col_idx];
        direct_sort := sort_cat = 'N'
            OR sort_type IN ('date'::regtype, 'timestamp'::regtype, 'timestamptz'::regtype,
                             'bool'::regtype)
            OR EXISTS (SELECT 1 FROM pg_type t WHERE t.oid = sort_type AND t.typtype = 'e');
        drop_empty := sort_cat = 'N'
            OR sort_type IN ('date'::regtype, 'timestamp'::regtype, 'timestamptz'::regtype);
        IF direct_sort THEN
            sort_expr := format('t.%I', sort_column);
        ELSE
            sort_expr := format('lower(t.%I::text)', sort_column);
        END IF;
        direction := CASE WHEN coalesce(sort_descending, false) THEN 'DESC' ELSE 'ASC' END;
        other_dir := CASE WHEN coalesce(sort_descending, false) THEN 'ASC' ELSE 'DESC' END;
        IF drop_empty THEN
            order_sql := format(' ORDER BY %s %s NULLS LAST', sort_expr, direction);
            rev_order_sql := format(' ORDER BY %s %s NULLS FIRST', sort_expr, other_dir);
        ELSE
            order_sql := format(
                ' ORDER BY (coalesce(t.%1$I::text, '''') = '''') ASC, %2$s %3$s NULLS LAST',
                sort_column, sort_expr, direction);
            rev_order_sql := format(
                ' ORDER BY (coalesce(t.%1$I::text, '''') = '''') DESC, %2$s %3$s NULLS FIRST',
                sort_column, sort_expr, other_dir);
        END IF;
        IF parts.all_columns IS NOT NULL THEN
            SELECT string_agg(format('t.%I::text ASC NULLS LAST', c), ', ' ORDER BY ord),
                   string_agg(format('t.%I::text DESC NULLS FIRST', c), ', ' ORDER BY ord)
              INTO tie_sql, rev_tie_sql
              FROM unnest(parts.all_columns) WITH ORDINALITY AS u(c, ord);
            order_sql := order_sql || ', ' || tie_sql;
            rev_order_sql := rev_order_sql || ', ' || rev_tie_sql;
        END IF;
    END IF;
    where_sql := blank.list_filter_where(list_id, filters)
                 || blank.list_search_where(list_id, search_words);
    narrowed := scope IS NOT NULL
        OR (CASE WHEN jsonb_typeof(filters) = 'array'
                 THEN jsonb_array_length(filters) ELSE 0 END) > 0
        OR EXISTS (SELECT 1 FROM unnest(coalesce(search_words, ARRAY[]::text[])) AS w
                    WHERE coalesce(w, '') <> '');

    IF narrowed THEN
        RETURN QUERY EXECUTE format(
            'WITH matched AS MATERIALIZED (SELECT * FROM org.%I t%s) '
            'SELECT r.cells, r.keys, r.row_key, c.n::bigint AS matching '
            'FROM (SELECT count(*) AS n FROM matched) c '
            'LEFT JOIN LATERAL ('
            '  SELECT %s AS cells, %s AS keys, %s AS row_key '
            '  FROM (SELECT * FROM matched t%s LIMIT $4 OFFSET $5) t'
            ') r ON true',
            list_id, where_sql, parts.cells, parts.keys, parts.row_key, order_sql)
            USING scope, filters, search_words, limit_rows, offset_rows;
        RETURN;
    END IF;
    EXECUTE format('SELECT count(*) FROM org.%I t%s', list_id, where_sql)
       INTO matched USING scope, filters, search_words;
    reverse := sort_column IS NOT NULL AND matched > offset_rows
        AND greatest(matched - offset_rows - limit_rows, 0) < offset_rows;
    plain_query := NULL;
    IF sort_column IS NULL AND matched > offset_rows
       AND greatest(matched - offset_rows - limit_rows, 0) < offset_rows THEN
        SELECT p.query, p.outer_order INTO plain_query, plain_order
          FROM blank.list_plain_reverse(list_id) p;
    END IF;
    rev_limit := least(limit_rows, greatest(matched - offset_rows, 0));
    rev_offset := greatest(matched - offset_rows - limit_rows, 0);
    RETURN QUERY EXECUTE format(
        'SELECT r.cells, r.keys, r.row_key, $6::bigint AS matching '
        'FROM (SELECT 1) AS one LEFT JOIN LATERAL ('
        '  SELECT %s AS cells, %s AS keys, %s AS row_key '
        '  FROM (SELECT * FROM %s t%s%s LIMIT $4 OFFSET $5) t%s'
        ') r ON true',
        parts.cells, parts.keys, parts.row_key,
        CASE WHEN plain_query IS NULL THEN format('org.%I', list_id)
             ELSE format('(%s)', plain_query) END,
        where_sql,
        CASE WHEN reverse THEN rev_order_sql WHEN plain_query IS NOT NULL THEN '' ELSE order_sql END,
        CASE WHEN plain_query IS NOT NULL THEN plain_order WHEN reverse THEN order_sql ELSE '' END)
        USING scope, filters, search_words,
              CASE WHEN reverse OR plain_query IS NOT NULL THEN rev_limit ELSE limit_rows END,
              CASE WHEN reverse OR plain_query IS NOT NULL THEN rev_offset ELSE offset_rows END,
              matched;
END
$$;

REVOKE ALL ON FUNCTION blank.find_list_rows(text, integer, integer, text, text, boolean,
                                            text[], jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.find_list_rows(text, integer, integer, text, text, boolean,
                                               text[], jsonb) TO org;
