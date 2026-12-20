-- Each new line of row history names the person whose session made it. Lines from before
-- the people round stay empty: they were made by the first person.
ALTER TABLE blank_core.row_history ADD COLUMN person text;
ALTER TABLE blank_core.row_history ALTER COLUMN person SET DEFAULT session_user;

-- A change a person makes by hand, and an action behind a button, write the history of
-- every row they change in the same transaction as the change. Taking one back writes
-- the history of every row it puts back, with the other way round values. The audit log
-- names the person the session runs as.
CREATE OR REPLACE FUNCTION blank.hand_change_kept(change_id bigint, key uuid, undo_list jsonb,
                                                  change_count integer) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
DECLARE
    kept bigint;
    counted integer := greatest(coalesce(change_count, 0), 0);
BEGIN
    IF undo_list IS NULL OR jsonb_typeof(undo_list) <> 'array' THEN
        RAISE EXCEPTION 'the undo list must be a list';
    END IF;
    UPDATE blank_core.hand_changes h
       SET undo = undo_list,
           change_count = counted,
           applied = true,
           token = NULL
     WHERE h.id = change_id AND h.token = key AND NOT h.applied
     RETURNING h.id INTO kept;
    IF kept IS NULL THEN
        RAISE EXCEPTION 'change % cannot be kept', change_id;
    END IF;
    INSERT INTO blank_core.audit_log (actor, action, subject, detail)
    VALUES (session_user, 'change.applied', 'change:' || change_id,
            jsonb_build_object('count', counted));
    PERFORM blank_core.record_row_history(undo_list, 'you', false);
END
$$;

CREATE OR REPLACE FUNCTION blank.hand_change_undone(change_id bigint, key uuid) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
DECLARE
    counted integer;
    stored_undo jsonb;
BEGIN
    SELECT h.change_count, h.undo INTO counted, stored_undo
      FROM blank_core.hand_changes h
     WHERE h.id = change_id AND h.token = key AND h.applied AND h.undone_at IS NULL
       FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'change % cannot be marked as undone', change_id;
    END IF;
    UPDATE blank_core.hand_changes
       SET undone_at = now(), token = NULL
     WHERE id = change_id;
    INSERT INTO blank_core.audit_log (actor, action, subject, detail)
    VALUES (session_user, 'change.undone', 'change:' || change_id,
            jsonb_build_object('count', counted));
    PERFORM blank_core.record_row_history(stored_undo, 'undo', true);
END
$$;
