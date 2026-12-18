-- A list's columns in order. kind is 'number', 'date', 'flag' or 'text'.
CREATE FUNCTION blank.list_columns(list_id text) RETURNS TABLE (name text, kind text)
LANGUAGE sql
STABLE
SET search_path = pg_catalog
AS $$
    SELECT a.attname::text,
           CASE t.typcategory WHEN 'N' THEN 'number' WHEN 'D' THEN 'date' WHEN 'B' THEN 'flag' ELSE 'text' END
      FROM pg_class c
      JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
      JOIN pg_type t ON t.oid = a.atttypid
     WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
       AND c.relkind IN ('r', 'p', 'v', 'm')
       AND blank.list_settings(obj_description(c.oid, 'pg_class')) IS NOT NULL
     ORDER BY a.attnum
$$;

-- One page of a list's rows. Every cell is text made ready to read: numbers with digit
-- grouping, dates as month and day (with the year when it is not this year), or the
-- column's own to_char pattern from the list's "formats".
CREATE FUNCTION blank.list_rows(list_id text, row_limit integer, row_offset integer)
RETURNS SETOF text[]
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    rel      oid;
    settings jsonb;
    cells    text;
BEGIN
    SELECT c.oid, blank.list_settings(obj_description(c.oid, 'pg_class')) INTO rel, settings
      FROM pg_class c
     WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
       AND c.relkind IN ('r', 'p', 'v', 'm');
    IF rel IS NULL OR settings IS NULL THEN
        RAISE EXCEPTION 'there is no list "%"', list_id;
    END IF;

    SELECT string_agg(
               CASE
                   WHEN t.typcategory IN ('N', 'D') AND jsonb_typeof(settings->'formats'->(a.attname::text)) = 'string'
                       THEN format('to_char(t.%I, %L)', a.attname, settings->'formats'->>(a.attname::text))
                   WHEN t.typcategory = 'N' AND a.atttypid IN ('int2'::regtype, 'int4'::regtype, 'int8'::regtype)
                       THEN format('to_char(t.%I, ''FM999,999,999,999,999,990'')', a.attname)
                   WHEN t.typcategory = 'N'
                       THEN format('rtrim(to_char(t.%I, ''FM999,999,999,999,999,990.999999''), ''.'')', a.attname)
                   WHEN a.atttypid = 'date'::regtype
                       THEN format('to_char(t.%1$I, CASE WHEN date_part(''year'', t.%1$I) = date_part(''year'', current_date) THEN ''Mon FMDD'' ELSE ''Mon FMDD, YYYY'' END)', a.attname)
                   WHEN a.atttypid IN ('timestamp'::regtype, 'timestamptz'::regtype)
                       THEN format('to_char(t.%1$I, CASE WHEN date_part(''year'', t.%1$I) = date_part(''year'', current_date) THEN ''Mon FMDD, FMHH12:MI am'' ELSE ''Mon FMDD, YYYY'' END)', a.attname)
                   ELSE format('t.%I::text', a.attname)
               END, ', ' ORDER BY a.attnum)
      INTO cells
      FROM pg_attribute a
      JOIN pg_type t ON t.oid = a.atttypid
     WHERE a.attrelid = rel AND a.attnum > 0 AND NOT a.attisdropped;

    RETURN QUERY EXECUTE format('SELECT ARRAY[%s]::text[] FROM org.%I t LIMIT $1 OFFSET $2', cells, list_id)
        USING greatest(row_limit, 0), greatest(row_offset, 0);
END
$$;

REVOKE ALL ON FUNCTION blank.list_columns(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.list_rows(text, integer, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_columns(text) TO org;
GRANT EXECUTE ON FUNCTION blank.list_rows(text, integer, integer) TO org;
