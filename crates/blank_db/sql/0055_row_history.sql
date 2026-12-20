-- What happened to each row Blank changed: one line per table row touched, written in
-- the same transaction as the change that touched it. Like the audit log, rows can be
-- added and read, never changed or removed. It lives in blank_core, where role org has
-- no access.

CREATE TABLE blank_core.row_history (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    at         timestamptz NOT NULL DEFAULT now(),
    table_name text NOT NULL,
    row_key    jsonb NOT NULL,
    what       text NOT NULL CHECK (what IN ('added', 'changed', 'deleted')),
    who        text NOT NULL CHECK (who IN ('you', 'ai', 'undo')),
    changes    jsonb NOT NULL DEFAULT '{}'::jsonb
);

CREATE FUNCTION blank_core.refuse_row_history_change() RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'the row history can only be added to';
END
$$;

CREATE TRIGGER row_history_rows_stay BEFORE UPDATE OR DELETE ON blank_core.row_history
    FOR EACH ROW EXECUTE FUNCTION blank_core.refuse_row_history_change();
CREATE TRIGGER row_history_stays BEFORE TRUNCATE ON blank_core.row_history
    FOR EACH STATEMENT EXECUTE FUNCTION blank_core.refuse_row_history_change();

REVOKE ALL ON TABLE blank_core.row_history FROM PUBLIC;
REVOKE ALL ON TABLE blank_core.row_history FROM org;

-- Adds one history line for each row a change touched. undo_list is what
-- blank.apply_changes or blank.apply_hand_changes returned (newest change first):
-- a delete entry means the row was added, an insert entry means it was deleted, and an
-- update entry holds the columns that ended up different with their values before
-- (set) and after (expect). When undoing is true the list is the one stored to take a
-- change back, so before and after are the other way round.
-- Rows changed by the SQL script of a structure change itself, and rows of another table
-- changed by a trigger, are not in this list and have no history line.
CREATE FUNCTION blank_core.record_row_history(undo_list jsonb, who text, undoing boolean)
RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
    entry      jsonb;
    tbl        text;
    op         text;
    pk_cols    text[];
    key_json   jsonb;
    before_doc jsonb;
    after_doc  jsonb;
    changes    jsonb;
    line_count integer;
BEGIN
    IF undo_list IS NULL OR jsonb_typeof(undo_list) <> 'array' THEN
        RETURN;
    END IF;
    IF who NOT IN ('you', 'ai', 'undo') THEN
        RAISE EXCEPTION 'unknown history kind';
    END IF;
    line_count := jsonb_array_length(undo_list);
    FOR i IN 1..line_count LOOP
        IF undoing THEN
            entry := undo_list->(i - 1);
        ELSE
            entry := undo_list->(line_count - i);
        END IF;
        op := entry->>'op';
        tbl := entry->>'table';
        IF op = 'delete' THEN
            -- The row was added by the change.
            INSERT INTO blank_core.row_history (table_name, row_key, what, who)
            VALUES (tbl, entry->'key', 'added', who);
        ELSIF op = 'insert' THEN
            -- The row was deleted by the change. Its key comes from the row as it was.
            SELECT array_agg(a.attname::text ORDER BY k.ord) INTO pk_cols
              FROM pg_catalog.pg_class c
              JOIN pg_catalog.pg_index i ON i.indrelid = c.oid AND i.indisprimary
             CROSS JOIN LATERAL unnest(i.indkey::smallint[]) WITH ORDINALITY AS k(attnum, ord)
              JOIN pg_catalog.pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = k.attnum
             WHERE c.relnamespace = 'org'::regnamespace AND c.relname = tbl;
            IF pk_cols IS NULL THEN
                RAISE EXCEPTION 'a table in the history has no primary key';
            END IF;
            SELECT jsonb_object_agg(c, entry->'row'->c) INTO key_json FROM unnest(pk_cols) AS c;
            INSERT INTO blank_core.row_history (table_name, row_key, what, who)
            VALUES (tbl, key_json, 'deleted', who);
        ELSIF op = 'update' THEN
            -- The row was changed. Only the columns that ended up different are in the entry.
            IF undoing THEN
                before_doc := coalesce(entry->'expect', '{}'::jsonb);
                after_doc := coalesce(entry->'set', '{}'::jsonb);
            ELSE
                before_doc := coalesce(entry->'set', '{}'::jsonb);
                after_doc := coalesce(entry->'expect', '{}'::jsonb);
            END IF;
            SELECT coalesce(
                       jsonb_object_agg(k.col, jsonb_build_object(
                           'before', before_doc->k.col,
                           'after', after_doc->k.col)),
                       '{}'::jsonb)
              INTO changes
              FROM jsonb_object_keys(before_doc) AS k(col);
            INSERT INTO blank_core.row_history (table_name, row_key, what, who, changes)
            VALUES (tbl, entry->'key', 'changed', who, changes);
        ELSE
            RAISE EXCEPTION 'an unknown history entry';
        END IF;
    END LOOP;
END
$$;

REVOKE ALL ON FUNCTION blank_core.record_row_history(jsonb, text, boolean) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank_core.record_row_history(jsonb, text, boolean) FROM org;
