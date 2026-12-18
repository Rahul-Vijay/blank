-- A change that was undone can be applied again. On Today, undoing a row puts it back to
-- waiting, and approving it once more has to work. Everything else is as before.
CREATE OR REPLACE FUNCTION blank.migration_applied(migration_id bigint, key uuid) RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
DECLARE
    who text;
BEGIN
    SELECT m.token_actor INTO who
      FROM blank_core.migrations m
     WHERE m.id = migration_id AND m.status IN ('proposed', 'undone') AND m.token = key
       FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'migration % cannot be marked as applied', migration_id;
    END IF;

    UPDATE blank_core.migrations
       SET status = 'applied',
           decided_at = now(),
           undone_at = NULL,
           error = NULL,
           apply_order = nextval('blank_core.migration_apply_order'),
           token = NULL,
           token_actor = NULL
     WHERE id = migration_id;

    INSERT INTO blank_core.audit_log (actor, action, subject)
    VALUES (coalesce(who, 'unknown'), 'migration.applied', 'migration:' || migration_id);
END
$$;
