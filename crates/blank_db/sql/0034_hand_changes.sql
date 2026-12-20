-- A change a person makes by hand is kept with the list that undoes it. It never goes
-- on Today, and its audit line comes with it in the same transaction. Like an approval,
-- the row on the core side is issued with a one-time key before the org transaction
-- runs, so a change and its record are kept or dropped together.

CREATE TABLE blank_core.hand_changes (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    at           timestamptz NOT NULL DEFAULT now(),
    undo         jsonb NOT NULL DEFAULT '[]'::jsonb,
    change_count integer NOT NULL DEFAULT 0,
    applied      boolean NOT NULL DEFAULT false,
    undone_at    timestamptz,
    token        uuid
);

-- Called as the last step of the org transaction that applied a hand change. The record
-- is kept and the audit log gets a line with the actor owner.
CREATE FUNCTION blank.hand_change_kept(change_id bigint, key uuid, undo_list jsonb,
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
    VALUES ('owner', 'change.applied', 'change:' || change_id,
            jsonb_build_object('count', counted));
END
$$;

-- Called as the last step of the org transaction that took a hand change back. The
-- change is marked undone once, and the audit log gets a line with the actor owner.
CREATE FUNCTION blank.hand_change_undone(change_id bigint, key uuid) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
DECLARE
    counted integer;
BEGIN
    SELECT h.change_count INTO counted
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
    VALUES ('owner', 'change.undone', 'change:' || change_id,
            jsonb_build_object('count', counted));
END
$$;

REVOKE ALL ON FUNCTION blank.hand_change_kept(bigint, uuid, jsonb, integer) FROM PUBLIC;
REVOKE ALL ON FUNCTION blank.hand_change_undone(bigint, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.hand_change_kept(bigint, uuid, jsonb, integer) TO org;
GRANT EXECUTE ON FUNCTION blank.hand_change_undone(bigint, uuid) TO org;
