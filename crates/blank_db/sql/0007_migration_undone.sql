-- Called as the last step of the org transaction that ran a migration's down script.
-- The same one-time key rule as blank.migration_applied.
CREATE FUNCTION blank.migration_undone(migration_id bigint, key uuid) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
DECLARE
    who text;
BEGIN
    SELECT m.token_actor INTO who
      FROM blank_core.migrations m
     WHERE m.id = migration_id AND m.status = 'applied' AND m.token = key
       FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'migration % cannot be marked as undone', migration_id;
    END IF;

    UPDATE blank_core.migrations
       SET status = 'undone',
           undone_at = now(),
           error = NULL,
           apply_order = NULL,
           token = NULL,
           token_actor = NULL
     WHERE id = migration_id;

    INSERT INTO blank_core.audit_log (actor, action, subject)
    VALUES (coalesce(who, 'unknown'), 'migration.undone', 'migration:' || migration_id);
END
$$;

REVOKE ALL ON FUNCTION blank.migration_undone(bigint, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.migration_undone(bigint, uuid) TO org;
