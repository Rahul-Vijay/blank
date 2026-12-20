-- Approving a proposal from Today writes the history of every row it changes, in the
-- same transaction and under the same one-time key as the approval itself.
CREATE OR REPLACE FUNCTION blank.proposal_approved(proposal_id bigint, key uuid, undo_list jsonb) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
DECLARE
    who text;
BEGIN
    SELECT p.token_actor INTO who
      FROM blank_core.proposals p
     WHERE p.id = proposal_id AND p.status = 'waiting' AND p.token = key
       FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'proposal % cannot be marked as approved', proposal_id;
    END IF;
    IF undo_list IS NULL OR jsonb_typeof(undo_list) <> 'array' THEN
        RAISE EXCEPTION 'the undo list must be a list';
    END IF;

    UPDATE blank_core.proposals
       SET status = 'approved',
           decided_at = now(),
           undo = undo_list,
           error = NULL,
           token = NULL,
           token_actor = NULL
     WHERE id = proposal_id;

    INSERT INTO blank_core.audit_log (actor, action, subject)
    VALUES (coalesce(who, 'unknown'), 'proposal.approved', 'proposal:' || proposal_id);

    PERFORM blank_core.record_row_history(undo_list, 'ai', false);
END
$$;

REVOKE ALL ON FUNCTION blank.proposal_approved(bigint, uuid, jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.proposal_approved(bigint, uuid, jsonb) TO org;

-- Taking an approved proposal back writes the history of every row it puts back, in
-- the same transaction and under the same one-time key as the undo itself. The stored
-- undo list is read before it is cleared.
CREATE OR REPLACE FUNCTION blank.proposal_undone(proposal_id bigint, key uuid) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
DECLARE
    who text;
    stored_undo jsonb;
BEGIN
    SELECT p.token_actor, p.undo INTO who, stored_undo
      FROM blank_core.proposals p
     WHERE p.id = proposal_id AND p.status = 'approved' AND p.token = key
       FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'proposal % cannot be marked as undone', proposal_id;
    END IF;

    UPDATE blank_core.proposals
       SET status = 'waiting',
           decided_at = NULL,
           undo = NULL,
           error = NULL,
           token = NULL,
           token_actor = NULL
     WHERE id = proposal_id;

    INSERT INTO blank_core.audit_log (actor, action, subject)
    VALUES (coalesce(who, 'unknown'), 'proposal.undone', 'proposal:' || proposal_id);

    PERFORM blank_core.record_row_history(stored_undo, 'undo', true);
END
$$;

REVOKE ALL ON FUNCTION blank.proposal_undone(bigint, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.proposal_undone(bigint, uuid) TO org;
