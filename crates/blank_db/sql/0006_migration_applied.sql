-- Called as the last step of the org transaction that ran a migration's up script, so the
-- change and its record are kept or dropped together. The key is issued by Blank just
-- before, is never shown to org SQL, and works once.
CREATE FUNCTION blank.migration_applied(migration_id bigint, key uuid) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
DECLARE
    who text;
BEGIN
    SELECT m.token_actor INTO who
      FROM blank_core.migrations m
     WHERE m.id = migration_id AND m.status = 'proposed' AND m.token = key
       FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'migration % cannot be marked as applied', migration_id;
    END IF;

    UPDATE blank_core.migrations
       SET status = 'applied',
           decided_at = now(),
           error = NULL,
           apply_order = nextval('blank_core.migration_apply_order'),
           token = NULL,
           token_actor = NULL
     WHERE id = migration_id;

    INSERT INTO blank_core.audit_log (actor, action, subject)
    VALUES (coalesce(who, 'unknown'), 'migration.applied', 'migration:' || migration_id);
END
$$;

REVOKE ALL ON FUNCTION blank.migration_applied(bigint, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.migration_applied(bigint, uuid) TO org;
