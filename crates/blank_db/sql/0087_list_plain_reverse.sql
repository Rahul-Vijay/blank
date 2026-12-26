-- Reverse view order with order keys as extra columns, only when the view order ends
-- in a NOT NULL unique column; otherwise empty.
CREATE FUNCTION blank.list_plain_reverse(list_id text)
RETURNS TABLE (query text, outer_order text)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    view_oid oid; def text; n integer; i integer := 1; j integer; depth integer := 0;
    in_single boolean := false; in_double boolean := false; ch text; word text;
    last_word text := ''; pending_order integer; order_start integer;
    order_by_end integer; from_pos integer; clause text; raw text; item text;
    start_at integer := 1; items text[] := ARRAY[]::text[]; exprs text[] := ARRAY[]::text[];
    revs_sql text := ''; outer_sql text := ''; cnt integer := 0;
    bad boolean := false; is_desc boolean; has_nulls boolean; nulls_first boolean;
    extras text := ''; alias_name text; col_name text; table_name text; parts text[];
    m text[]; tbl oid; unique_col boolean;
BEGIN
    SELECT c.oid INTO view_oid FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id AND c.relkind = 'v';
    IF view_oid IS NULL THEN RETURN; END IF;
    def := pg_get_viewdef(view_oid, true);
    IF btrim(def) !~* '^select\s' THEN RETURN; END IF;
    n := length(def);
    WHILE i <= n LOOP
        ch := substr(def, i, 1);
        IF in_single THEN
            IF ch = '''' THEN
                IF substr(def, i + 1, 1) = '''' THEN i := i + 1; ELSE in_single := false; END IF;
            END IF;
        ELSIF in_double THEN
            IF ch = '"' THEN
                IF substr(def, i + 1, 1) = '"' THEN i := i + 1; ELSE in_double := false; END IF;
            END IF;
        ELSIF ch = '''' THEN in_single := true;
        ELSIF ch = '"' THEN in_double := true;
        ELSIF ch = '(' THEN depth := depth + 1;
        ELSIF ch = ')' THEN depth := depth - 1;
        ELSIF depth = 0 AND ch ~ '[A-Za-z_]' THEN
            j := i;
            WHILE j <= n AND substr(def, j, 1) ~ '[A-Za-z0-9_]' LOOP j := j + 1; END LOOP;
            word := lower(substr(def, i, j - i));
            IF word = 'from' AND from_pos IS NULL THEN from_pos := i;
            ELSIF last_word = 'order' AND word = 'by' THEN
                order_start := pending_order;
                order_by_end := j;
            ELSIF word IN ('limit', 'offset', 'fetch', 'union', 'intersect', 'except', 'into', 'for') THEN
                bad := true;
            ELSIF last_word = 'select' AND word = 'distinct' THEN bad := true;
            END IF;
            IF word = 'order' AND from_pos IS NOT NULL THEN pending_order := i; END IF;
            last_word := word;
            i := j;
            CONTINUE;
        END IF;
        i := i + 1;
    END LOOP;
    IF bad OR from_pos IS NULL OR order_start IS NULL OR order_by_end IS NULL THEN RETURN; END IF;
    clause := btrim(substr(def, order_by_end + 1));
    IF right(clause, 1) = ';' THEN clause := rtrim(left(clause, length(clause) - 1)); END IF;
    IF clause = '' THEN RETURN; END IF;
    depth := 0; in_single := false; in_double := false; start_at := 1; i := 1;
    WHILE i <= length(clause) LOOP
        ch := substr(clause, i, 1);
        IF in_single THEN
            IF ch = '''' THEN
                IF substr(clause, i + 1, 1) = '''' THEN i := i + 1; ELSE in_single := false; END IF;
            END IF;
        ELSIF in_double THEN
            IF ch = '"' THEN
                IF substr(clause, i + 1, 1) = '"' THEN i := i + 1; ELSE in_double := false; END IF;
            END IF;
        ELSIF ch = '''' THEN in_single := true;
        ELSIF ch = '"' THEN in_double := true;
        ELSIF ch = '(' THEN depth := depth + 1;
        ELSIF ch = ')' THEN depth := depth - 1;
        ELSIF ch = ',' AND depth = 0 THEN
            items := array_append(items, substr(clause, start_at, i - start_at));
            start_at := i + 1;
        END IF;
        i := i + 1;
    END LOOP;
    items := array_append(items, substr(clause, start_at));

    FOREACH raw IN ARRAY items LOOP
        item := btrim(raw);
        IF item = '' OR lower(item) ~ '\musing\M' THEN RETURN; END IF;
        has_nulls := false; is_desc := false;
        IF lower(item) ~ '\mnulls\s+(first|last)$' THEN
            nulls_first := lower(item) ~ '\mnulls\s+first$';
            item := btrim(regexp_replace(item, '\s+nulls\s+(first|last)\s*$', '', 'i'));
            has_nulls := true;
        END IF;
        IF lower(item) ~ '\m(asc|desc)$' THEN
            is_desc := lower(item) ~ '\mdesc$';
            item := btrim(regexp_replace(item, '\s+(asc|desc)\s*$', '', 'i'));
        END IF;
        IF NOT has_nulls THEN nulls_first := is_desc; END IF;
        cnt := cnt + 1;
        exprs := array_append(exprs, item);
        revs_sql := CASE WHEN revs_sql = '' THEN '' ELSE revs_sql || ', ' END
            || item || CASE WHEN is_desc THEN ' ASC' ELSE ' DESC' END
            || CASE WHEN nulls_first THEN ' NULLS LAST' ELSE ' NULLS FIRST' END;
        outer_sql := CASE WHEN outer_sql = '' THEN '' ELSE outer_sql || ', ' END
            || format('blank_o%s %s%s', cnt, CASE WHEN is_desc THEN 'DESC' ELSE 'ASC' END,
                      CASE WHEN nulls_first THEN ' NULLS FIRST' ELSE ' NULLS LAST' END);
    END LOOP;

    parts := regexp_match(exprs[array_length(exprs, 1)],
                          '^\s*([A-Za-z_][A-Za-z0-9_]*)\.("?[A-Za-z_][A-Za-z0-9_]*"?)\s*$');
    IF parts IS NULL THEN RETURN; END IF;
    alias_name := parts[1];
    col_name := btrim(parts[2], '"');
    FOR m IN SELECT regexp_matches(def,
        '(?:from|join)\s+([a-zA-Z_][a-zA-Z0-9_]*(?:\.[a-zA-Z_][a-zA-Z0-9_]*)?)\s+(?:as\s+)?([a-zA-Z_][a-zA-Z0-9_]*)',
        'gi') LOOP
        IF m[2] = alias_name THEN table_name := m[1]; END IF;
    END LOOP;
    IF table_name IS NULL THEN RETURN; END IF;
    IF position('.' in table_name) = 0 THEN table_name := 'org.' || table_name; END IF;
    tbl := to_regclass(table_name)::oid;
    IF tbl IS NULL THEN RETURN; END IF;
    SELECT EXISTS (
        SELECT 1 FROM pg_attribute a
          JOIN pg_index x ON x.indrelid = a.attrelid AND x.indisunique AND x.indisvalid
            AND x.indpred IS NULL AND x.indnatts = 1 AND x.indkey[0] = a.attnum
         WHERE a.attrelid = tbl AND a.attname = col_name AND a.attnotnull AND NOT a.attisdropped
    ) INTO unique_col;
    IF NOT coalesce(unique_col, false) THEN RETURN; END IF;

    FOR i IN 1 .. array_length(exprs, 1) LOOP
        extras := extras || format(', (%s) AS blank_o%s', exprs[i], i);
    END LOOP;
    query := rtrim(substr(def, 1, from_pos - 1)) || extras || E'\n'
             || substr(def, from_pos, order_start - from_pos)
             || ' ORDER BY ' || revs_sql;
    outer_order := ' ORDER BY ' || outer_sql;
    RETURN NEXT;
END
$$;

REVOKE ALL ON FUNCTION blank.list_plain_reverse(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_plain_reverse(text) TO org;
