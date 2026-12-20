-- Blank's own functions now run for every person in the workspace. Ten functions used to
-- refuse anyone but role org; they are made again here from their current definitions, with
-- that refusal taken out. Each now runs as the person who calls it, not only as role org.
GRANT USAGE ON SCHEMA blank TO PUBLIC;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA blank TO PUBLIC;

CREATE OR REPLACE FUNCTION blank.act(act_name text, key text, input jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
DECLARE
    built jsonb;
BEGIN
    IF NOT blank.has_act(act_name) THEN
        RAISE EXCEPTION 'the workspace has no action "%"', coalesce(act_name, '');
    END IF;
    EXECUTE pg_catalog.format('SELECT org.%I($1::text, $2::jsonb)', 'act_' || act_name)
       INTO built USING key, input;
    RETURN built;
END
$function$
;

CREATE OR REPLACE FUNCTION blank.apply_changes(changes jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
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
$function$
;

CREATE OR REPLACE FUNCTION blank.apply_hand_changes(changes jsonb)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
DECLARE
    change      jsonb;
    op          text;
    current_op  text;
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
    fk          record;
    points      boolean;
BEGIN
    IF changes IS NULL OR jsonb_typeof(changes) <> 'array' THEN
        RAISE EXCEPTION 'changes must be a list';
    END IF;

    BEGIN
        FOR change IN SELECT value FROM jsonb_array_elements(changes) LOOP
            op := change->>'op';
            current_op := op;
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
                    RAISE EXCEPTION USING ERRCODE = 'BK101',
                        MESSAGE = format('no row in "%s" has the key %s', tbl, key_doc);
                END IF;
                IF change ? 'expect' AND EXISTS (
                    SELECT 1 FROM jsonb_each(change->'expect') AS e
                     WHERE before_row->e.key IS DISTINCT FROM e.value
                ) THEN
                    RAISE EXCEPTION USING ERRCODE = 'BK101',
                        MESSAGE = format('the row %s of "%s" has changed since', key_doc, tbl);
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
                    -- Refuse when any row still points at this one, whatever the foreign
                    -- key's delete rule would do to it. Table and column names come from the
                    -- catalog and are quoted; the key is bound.
                    FOR fk IN
                        SELECT cn.nspname::text AS child_schema,
                               cl.relname::text AS child_table,
                               (SELECT string_agg(format('c.%I', a.attname), ', ' ORDER BY u.ord)
                                  FROM unnest(con.conkey) WITH ORDINALITY AS u(attnum, ord)
                                  JOIN pg_catalog.pg_attribute a
                                    ON a.attrelid = con.conrelid AND a.attnum = u.attnum) AS child_cols,
                               (SELECT string_agg(format('p.%I', a.attname), ', ' ORDER BY u.ord)
                                  FROM unnest(con.confkey) WITH ORDINALITY AS u(attnum, ord)
                                  JOIN pg_catalog.pg_attribute a
                                    ON a.attrelid = con.confrelid AND a.attnum = u.attnum) AS parent_cols
                          FROM pg_catalog.pg_constraint con
                          JOIN pg_catalog.pg_class cl ON cl.oid = con.conrelid
                          JOIN pg_catalog.pg_namespace cn ON cn.oid = cl.relnamespace
                         WHERE con.contype = 'f' AND con.confrelid = rel
                    LOOP
                        EXECUTE format(
                            'SELECT EXISTS (SELECT 1 FROM %1$I.%2$I c WHERE (%3$s) = ' ||
                            '(SELECT %4$s FROM org.%5$I p WHERE (%6$s) = ' ||
                            '(SELECT %6$s FROM jsonb_populate_record(NULL::org.%5$I, $1))))',
                            fk.child_schema, fk.child_table, fk.child_cols, fk.parent_cols,
                            tbl, key_list)
                           INTO points USING key_json;
                        IF points THEN
                            RAISE EXCEPTION USING ERRCODE = 'BK102',
                                MESSAGE = 'other rows still point to this row';
                        END IF;
                    END LOOP;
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
    EXCEPTION
        WHEN foreign_key_violation THEN
            IF current_op = 'delete' THEN
                RAISE EXCEPTION USING ERRCODE = 'BK102',
                    MESSAGE = 'other rows still point to this row';
            ELSE
                RAISE EXCEPTION USING ERRCODE = 'BK103',
                    MESSAGE = 'the row this points to is not there';
            END IF;
    END;
END
$function$
;

CREATE OR REPLACE FUNCTION blank.handle(kind text, fact jsonb)
 RETURNS SETOF jsonb
 LANGUAGE plpgsql
AS $function$
BEGIN
    IF NOT blank.has_handler(kind) THEN
        RAISE EXCEPTION 'the workspace has nothing that handles "%"', coalesce(kind, '');
    END IF;
    RETURN QUERY EXECUTE format('SELECT to_jsonb(h) FROM org.%I($1) AS h', 'on_' || kind)
        USING fact;
END
$function$
;

CREATE OR REPLACE FUNCTION blank.list_aside(list_id text, scope text DEFAULT NULL::text)
 RETURNS text
 LANGUAGE plpgsql
AS $function$
DECLARE
    named text;
    said  text;
BEGIN
    SELECT s.settings->>'aside' INTO named
      FROM (SELECT blank.list_settings(obj_description(c.oid, 'pg_class')) AS settings
              FROM pg_class c
             WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
               AND c.relkind IN ('r', 'p', 'v', 'm')) s
     WHERE jsonb_typeof(s.settings->'aside') = 'string';
    IF named IS NULL OR named !~ '^[a-z][a-z0-9_]{0,62}$'
       OR to_regprocedure(format('org.%I(text)', named)) IS NULL THEN
        RETURN NULL;
    END IF;
    BEGIN
        EXECUTE format('SELECT (org.%I($1))::text', named) INTO said USING scope;
    EXCEPTION WHEN others THEN
        -- A line that cannot be worked out is left out. The list still opens.
        RETURN NULL;
    END;
    -- One line, and not a long one: blanks and line breaks become single blanks.
    said := btrim(regexp_replace(said, '\s+', ' ', 'g'));
    RETURN nullif(btrim(left(said, 80)), '');
END
$function$
;

CREATE OR REPLACE FUNCTION blank.list_tiles(list_id text, scope text DEFAULT NULL::text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
DECLARE
    named text;
    built jsonb;
BEGIN
    SELECT s.settings->>'tiles' INTO named
      FROM (SELECT blank.list_settings(obj_description(c.oid, 'pg_class')) AS settings
              FROM pg_class c
             WHERE c.relnamespace = 'org'::regnamespace AND c.relname = list_id
               AND c.relkind IN ('r', 'p', 'v', 'm')) s
     WHERE jsonb_typeof(s.settings->'tiles') = 'string';
    IF named IS NULL OR named !~ '^[a-z][a-z0-9_]{0,62}$'
       OR to_regprocedure(format('org.%I(text)', named)) IS NULL THEN
        RETURN NULL;
    END IF;
    BEGIN
        EXECUTE format('SELECT to_jsonb(org.%I($1))', named) INTO built USING scope;
    EXCEPTION WHEN others THEN
        -- Figures that cannot be worked out are left out. The list still opens.
        RETURN NULL;
    END;
    RETURN built;
END
$function$
;

CREATE OR REPLACE FUNCTION blank.page(page_id text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
DECLARE
    built jsonb;
BEGIN
    IF NOT blank.has_page(page_id) THEN
        RAISE EXCEPTION 'the workspace has no page "%"', coalesce(page_id, '');
    END IF;
    EXECUTE pg_catalog.format('SELECT pg_catalog.to_jsonb(org.%I())', 'page_' || page_id)
       INTO built;
    RETURN built;
END
$function$
;

CREATE OR REPLACE FUNCTION blank.run(script text)
 RETURNS void
 LANGUAGE plpgsql
AS $function$
BEGIN
    IF current_user = 'blank_core' THEN
        RAISE EXCEPTION 'blank.run is not for Blank''s own role';
    END IF;
    EXECUTE script;
END
$function$
;

CREATE OR REPLACE FUNCTION blank.sheet(kind text, key text)
 RETURNS jsonb
 LANGUAGE plpgsql
AS $function$
DECLARE
    built jsonb;
BEGIN
    IF NOT blank.has_sheet(kind) THEN
        RAISE EXCEPTION 'the workspace has no sheet "%"', coalesce(kind, '');
    END IF;
    EXECUTE format('SELECT to_jsonb(s) FROM org.%I($1) AS s', 'sheet_' || kind)
       INTO built
      USING key;
    RETURN built;
END
$function$
;

CREATE OR REPLACE FUNCTION blank.try_changes(changes jsonb)
 RETURNS text
 LANGUAGE plpgsql
AS $function$
DECLARE
    counted jsonb;
    s       record;
    why     text;
    detail  text;
BEGIN
    -- Where every sequence stands: its last number, or nothing when it gave none yet.
    SELECT coalesce(jsonb_object_agg(q.sequencename, q.last_value), '{}'::jsonb) INTO counted
      FROM pg_catalog.pg_sequences q
     WHERE q.schemaname = 'org';
    BEGIN
        PERFORM blank.apply_changes(changes);
        -- Leaving this block with an error takes back everything the list changed.
        RAISE EXCEPTION USING ERRCODE = 'BK001', MESSAGE = 'the trial is over';
    EXCEPTION
        WHEN SQLSTATE 'BK001' THEN
            why := NULL;
        WHEN others THEN
            GET STACKED DIAGNOSTICS why = MESSAGE_TEXT, detail = PG_EXCEPTION_DETAIL;
            why := why || coalesce(E'\nDetail: ' || nullif(detail, ''), '');
    END;
    FOR s IN
        SELECT q.sequencename::text AS name, q.start_value
          FROM pg_catalog.pg_sequences q
         WHERE q.schemaname = 'org' AND counted ? q.sequencename::text
           AND q.last_value IS DISTINCT FROM (counted->>q.sequencename::text)::bigint
    LOOP
        PERFORM pg_catalog.setval(format('org.%I', s.name)::regclass,
                                  coalesce((counted->>s.name)::bigint, s.start_value),
                                  counted->>s.name IS NOT NULL);
    END LOOP;
    RETURN why;
END
$function$
;
