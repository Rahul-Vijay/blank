-- The different values of one shown column of a list, or its scope column, each written
-- as plain text the way a filter's "keep" takes it, with how many rows hold it. In the
-- order of an enum's values, else by the alphabet, an empty value last. At most
-- value_limit rows are given.
-- BK201: the list has no such column.
CREATE FUNCTION blank.list_column_values(
    list_id text,
    column_name text,
    scope text,
    value_limit integer)
RETURNS TABLE (value text, row_count bigint)
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    col_type        oid;
    col_kind        text;
    scope_column    text;
    effective_scope text;
    enum_labels     text[];
    where_sql       text;
    capped          integer;
BEGIN
    SELECT s.type_id, t.typtype::text
      INTO col_type, col_kind
      FROM blank.list_shape(list_id) s
      JOIN pg_type t ON t.oid = s.type_id
     WHERE s.name = column_name
       AND (s.shown OR s.name = blank.list_scope_column(list_id))
     LIMIT 1;
    IF col_type IS NULL THEN
        RAISE EXCEPTION USING ERRCODE = 'BK201',
            MESSAGE = 'the list has no such column';
    END IF;

    scope_column := blank.list_scope_column(list_id);
    effective_scope := CASE WHEN scope_column IS NOT NULL THEN scope ELSE NULL END;
    IF scope_column IS NOT NULL THEN
        where_sql := format('WHERE ($1::text IS NULL OR t.%I::text = $1)', scope_column);
    ELSE
        where_sql := 'WHERE $1::text IS NULL';
    END IF;
    capped := greatest(coalesce(value_limit, 0), 0);

    IF col_kind = 'e' THEN
        SELECT array_agg(e.enumlabel::text ORDER BY e.enumsortorder)
          INTO enum_labels
          FROM pg_enum e
         WHERE e.enumtypid = col_type;
        RETURN QUERY EXECUTE format(
            'SELECT coalesce(t.%1$I::text, '''') AS value, pg_catalog.count(*)::bigint AS row_count '
            'FROM org.%2$I t %3$s '
            'GROUP BY coalesce(t.%1$I::text, '''') '
            'ORDER BY (coalesce(t.%1$I::text, '''') = '''') ASC, '
            '         pg_catalog.array_position($2::text[], coalesce(t.%1$I::text, '''')) ASC NULLS LAST '
            'LIMIT $3',
            column_name, list_id, where_sql)
            USING effective_scope, enum_labels, capped;
    ELSE
        RETURN QUERY EXECUTE format(
            'SELECT coalesce(t.%1$I::text, '''') AS value, pg_catalog.count(*)::bigint AS row_count '
            'FROM org.%2$I t %3$s '
            'GROUP BY coalesce(t.%1$I::text, '''') '
            'ORDER BY (coalesce(t.%1$I::text, '''') = '''') ASC, '
            '         coalesce(t.%1$I::text, '''') ASC '
            'LIMIT $2',
            column_name, list_id, where_sql)
            USING effective_scope, capped;
    END IF;
END
$$;

REVOKE ALL ON FUNCTION blank.list_column_values(text, text, text, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_column_values(text, text, text, integer) TO org;
