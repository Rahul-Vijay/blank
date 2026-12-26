-- The SQL text that builds a list's shown cells, the keys of their sheets, the row key
-- and every column's name, type and kind for a sort and its tie-breakers. `cells`,
-- `keys` and `row_key` are expressions over a row aliased `t`; nothing is formatted until
-- they are selected from a page already picked.
CREATE FUNCTION blank.list_row_sql(list_id text)
RETURNS TABLE (cells text, keys text, row_key text, all_columns text[],
               shown_names text[], shown_types oid[], shown_cats text[])
LANGUAGE plpgsql
STABLE
SET search_path = pg_catalog
AS $$
DECLARE
    cell_exprs  text[];
    key_exprs   text[];
    row_key_map jsonb;
BEGIN
    SELECT array_agg(s.name ORDER BY s.place),
           array_agg(s.type_id ORDER BY s.place),
           array_agg(s.category ORDER BY s.place),
           array_agg(coalesce(blank.list_cell_expr(list_id, s.name), 'NULL') ORDER BY s.place),
           array_agg(
               CASE WHEN s.key_column IS NULL THEN 'NULL'
                    ELSE format('t.%I::text', s.key_column) END
               ORDER BY s.place)
      INTO shown_names, shown_types, shown_cats, cell_exprs, key_exprs
      FROM blank.list_shape(list_id) s
     WHERE s.shown;

    SELECT array_agg(s.name ORDER BY s.place) INTO all_columns
      FROM blank.list_shape(list_id) s;

    IF cell_exprs IS NULL THEN
        cells := 'ARRAY[]::text[]';
        keys := 'ARRAY[]::text[]';
    ELSE
        cells := 'ARRAY[' || array_to_string(cell_exprs, ', ') || ']::text[]';
        keys := 'ARRAY[' || array_to_string(key_exprs, ', ') || ']::text[]';
    END IF;

    row_key_map := blank.list_row_key_map(list_id);
    IF row_key_map IS NULL THEN
        row_key := 'NULL::jsonb';
    ELSE
        SELECT format('jsonb_build_object(%s)',
                      string_agg(format('%L, t.%I', k.key, k.value #>> '{}'), ', ' ORDER BY k.key))
          INTO row_key
          FROM jsonb_each(row_key_map) AS k;
    END IF;
    RETURN NEXT;
END
$$;

REVOKE ALL ON FUNCTION blank.list_row_sql(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_row_sql(text) TO org;
