-- Swaps each {"$ref": "name.column"} value in a flat JSON object for that column of the row
-- an earlier change named with "as".
CREATE FUNCTION blank.resolve_refs(doc jsonb, named jsonb) RETURNS jsonb
LANGUAGE plpgsql
IMMUTABLE
AS $$
DECLARE
    k      text;
    v      jsonb;
    ref    text;
    label  text;
    col    text;
    result jsonb := doc;
BEGIN
    IF doc IS NULL OR jsonb_typeof(doc) <> 'object' THEN
        RETURN doc;
    END IF;
    FOR k, v IN SELECT e.key, e.value FROM jsonb_each(doc) AS e LOOP
        IF jsonb_typeof(v) = 'object' AND v ? '$ref' AND v - '$ref' = '{}'::jsonb THEN
            ref := v->>'$ref';
            label := split_part(ref, '.', 1);
            col := substr(ref, length(label) + 2);
            IF ref IS NULL OR col = '' OR NOT (named ? label) OR NOT ((named->label) ? col) THEN
                RAISE EXCEPTION 'nothing earlier in the list is named "%"', coalesce(ref, '');
            END IF;
            result := jsonb_set(result, ARRAY[k], named->label->col);
        END IF;
    END LOOP;
    RETURN result;
END
$$;

REVOKE ALL ON FUNCTION blank.resolve_refs(jsonb, jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.resolve_refs(jsonb, jsonb) TO org;

-- Applies a list of row changes to tables in the org schema, in order, and returns the list
-- that undoes them. It runs as the caller, role org, so the org's own triggers fire.
-- Each change is one of:
--   {"op": "insert", "table": "jobs", "row": {"customer_id": 7, "starts_on": "2027-01-04"}, "as": "job"}
--   {"op": "update", "table": "jobs", "key": {"id": 3}, "set": {"starts_on": "2027-01-05"}}
--   {"op": "delete", "table": "jobs", "key": {"id": 3}}
-- A key names one row by its primary key, so a table changed this way needs one.
-- "as" gives the row a change touched a name. A later change in the same list can use one of
-- its columns by writing {"$ref": "job.id"} where a value goes.
-- The changes in a returned undo list carry "expect": the row as this call left it. Undoing
-- refuses when the row no longer looks like that, so a newer edit is never overwritten.
CREATE FUNCTION blank.apply_changes(changes jsonb) RETURNS jsonb
LANGUAGE plpgsql
AS $$
DECLARE
    change      jsonb;
    op          text;
    tbl         text;
    rel         regclass;
    pk_cols     text[];
    stored_cols text[];
    key_list    text;
    col_list    text;
    row_doc     jsonb;
    key_doc     jsonb;
    set_doc     jsonb;
    before_row  jsonb;
    after_row   jsonb;
    key_json    jsonb;
    undo_set    jsonb;
    expect      jsonb;
    named       jsonb := '{}'::jsonb;
    undo        jsonb := '[]'::jsonb;
BEGIN
    IF current_user <> 'org' THEN
        RAISE EXCEPTION 'blank.apply_changes is only for role org';
    END IF;
    IF changes IS NULL OR jsonb_typeof(changes) <> 'array' THEN
        RAISE EXCEPTION 'changes must be a list';
    END IF;

    FOR change IN SELECT value FROM jsonb_array_elements(changes) LOOP
        op := change->>'op';
        tbl := change->>'table';
        IF tbl IS NULL THEN
            RAISE EXCEPTION 'a change names no table';
        END IF;
        SELECT c.oid::regclass INTO rel
          FROM pg_catalog.pg_class c
         WHERE c.relnamespace = 'org'::regnamespace AND c.relname = tbl AND c.relkind IN ('r', 'p');
        IF rel IS NULL THEN
            RAISE EXCEPTION 'there is no table "%" in org', tbl;
        END IF;

        SELECT array_agg(a.attname::text ORDER BY k.ord) INTO pk_cols
          FROM pg_catalog.pg_index i
         CROSS JOIN LATERAL unnest(i.indkey::smallint[]) WITH ORDINALITY AS k(attnum, ord)
          JOIN pg_catalog.pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = k.attnum
         WHERE i.indrelid = rel AND i.indisprimary;
        IF pk_cols IS NULL THEN
            RAISE EXCEPTION 'table "%" has no primary key', tbl;
        END IF;
        SELECT string_agg(format('%I', c), ', ') INTO key_list FROM unnest(pk_cols) AS c;

        -- Columns that hold a value of their own (not worked out from other columns).
        SELECT array_agg(a.attname::text ORDER BY a.attnum) INTO stored_cols
          FROM pg_catalog.pg_attribute a
         WHERE a.attrelid = rel AND a.attnum > 0 AND NOT a.attisdropped AND a.attgenerated = '';

        IF op = 'insert' THEN
            row_doc := blank.resolve_refs(change->'row', named);
            IF jsonb_typeof(row_doc) IS DISTINCT FROM 'object' THEN
                RAISE EXCEPTION 'an insert into "%" has no row', tbl;
            END IF;
            IF coalesce((change->>'exact')::boolean, false) THEN
                -- Putting a removed row back: every stored column, with the values it had.
                SELECT string_agg(format('%I', c), ', ') INTO col_list
                  FROM unnest(stored_cols) AS c WHERE row_doc ? c;
                EXECUTE format(
                    'INSERT INTO org.%1$I (%2$s) OVERRIDING SYSTEM VALUE SELECT %2$s FROM jsonb_populate_record(NULL::org.%1$I, $1) RETURNING to_jsonb(%1$I.*)',
                    tbl, col_list) USING row_doc INTO after_row;
            ELSE
                SELECT string_agg(format('%I', k), ', ') INTO col_list FROM jsonb_object_keys(row_doc) AS k;
                IF col_list IS NULL THEN
                    EXECUTE format('INSERT INTO org.%1$I DEFAULT VALUES RETURNING to_jsonb(%1$I.*)', tbl)
                       INTO after_row;
                ELSE
                    EXECUTE format(
                        'INSERT INTO org.%1$I (%2$s) SELECT %2$s FROM jsonb_populate_record(NULL::org.%1$I, $1) RETURNING to_jsonb(%1$I.*)',
                        tbl, col_list) USING row_doc INTO after_row;
                END IF;
            END IF;
            SELECT jsonb_object_agg(c, after_row->c) INTO key_json FROM unnest(pk_cols) AS c;
            SELECT jsonb_object_agg(c, after_row->c) INTO expect FROM unnest(stored_cols) AS c;
            undo := jsonb_build_array(jsonb_build_object(
                        'op', 'delete', 'table', tbl, 'key', key_json, 'expect', expect
                    )) || undo;
            IF change ? 'as' THEN
                named := named || jsonb_build_object(change->>'as', after_row);
            END IF;

        ELSIF op IN ('update', 'delete') THEN
            key_doc := blank.resolve_refs(change->'key', named);
            IF jsonb_typeof(key_doc) IS DISTINCT FROM 'object' THEN
                RAISE EXCEPTION 'a change to "%" has no key', tbl;
            END IF;
            EXECUTE format(
                'SELECT to_jsonb(t.*) FROM org.%1$I t WHERE (%2$s) = (SELECT %2$s FROM jsonb_populate_record(NULL::org.%1$I, $1)) FOR UPDATE',
                tbl, key_list) USING key_doc INTO before_row;
            IF before_row IS NULL THEN
                RAISE EXCEPTION 'no row in "%" has the key %', tbl, key_doc;
            END IF;
            IF change ? 'expect' AND EXISTS (
                SELECT 1 FROM jsonb_each(change->'expect') AS e
                 WHERE before_row->e.key IS DISTINCT FROM e.value
            ) THEN
                RAISE EXCEPTION 'the row % of "%" has changed since', key_doc, tbl;
            END IF;
            SELECT jsonb_object_agg(c, before_row->c) INTO key_json FROM unnest(pk_cols) AS c;

            IF op = 'update' THEN
                set_doc := blank.resolve_refs(change->'set', named);
                IF jsonb_typeof(set_doc) IS DISTINCT FROM 'object' OR set_doc = '{}'::jsonb THEN
                    RAISE EXCEPTION 'an update of "%" sets nothing', tbl;
                END IF;
                IF EXISTS (SELECT 1 FROM jsonb_object_keys(set_doc) AS k WHERE k = ANY (pk_cols)) THEN
                    RAISE EXCEPTION 'an update of "%" may not change its key', tbl;
                END IF;
                SELECT string_agg(format('%I', k), ', ') INTO col_list FROM jsonb_object_keys(set_doc) AS k;
                EXECUTE format(
                    'UPDATE org.%1$I t SET (%3$s) = (SELECT %3$s FROM jsonb_populate_record(NULL::org.%1$I, $2)) WHERE (%2$s) = (SELECT %2$s FROM jsonb_populate_record(NULL::org.%1$I, $1)) RETURNING to_jsonb(t.*)',
                    tbl, key_list, col_list) USING key_json, set_doc INTO after_row;
                -- Undo every stored column that ended up different, which also covers what
                -- the table's own triggers changed in this row.
                SELECT jsonb_object_agg(c, before_row->c), jsonb_object_agg(c, after_row->c)
                  INTO undo_set, expect
                  FROM unnest(stored_cols) AS c
                 WHERE before_row->c IS DISTINCT FROM after_row->c;
                IF undo_set IS NOT NULL THEN
                    undo := jsonb_build_array(jsonb_build_object(
                                'op', 'update', 'table', tbl, 'key', key_json,
                                'set', undo_set, 'expect', expect
                            )) || undo;
                END IF;
                IF change ? 'as' THEN
                    named := named || jsonb_build_object(change->>'as', after_row);
                END IF;
            ELSE
                EXECUTE format(
                    'DELETE FROM org.%1$I t WHERE (%2$s) = (SELECT %2$s FROM jsonb_populate_record(NULL::org.%1$I, $1))',
                    tbl, key_list) USING key_json;
                undo := jsonb_build_array(jsonb_build_object(
                            'op', 'insert', 'table', tbl, 'row', before_row, 'exact', true
                        )) || undo;
                IF change ? 'as' THEN
                    named := named || jsonb_build_object(change->>'as', before_row);
                END IF;
            END IF;
        ELSE
            RAISE EXCEPTION 'a change to "%" has an unknown op: %', tbl, coalesce(op, '(none)');
        END IF;
    END LOOP;

    RETURN undo;
END
$$;

REVOKE ALL ON FUNCTION blank.apply_changes(jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.apply_changes(jsonb) TO org;
