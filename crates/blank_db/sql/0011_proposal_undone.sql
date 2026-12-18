-- Called as the last step of the org transaction that took an approved proposal's changes
-- back. The proposal waits for approval again. The same one-time key rule as
-- blank.migration_applied.
CREATE FUNCTION blank.proposal_undone(proposal_id bigint, key uuid) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
DECLARE
    who text;
BEGIN
    SELECT p.token_actor INTO who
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
END
$$;

REVOKE ALL ON FUNCTION blank.proposal_undone(bigint, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.proposal_undone(bigint, uuid) TO org;
