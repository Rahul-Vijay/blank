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
