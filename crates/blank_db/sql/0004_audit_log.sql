-- A record of who did what. Rows can be added and read, never changed or removed.
CREATE TABLE blank_core.audit_log (
    id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    at      timestamptz NOT NULL DEFAULT now(),
    actor   text NOT NULL,
    action  text NOT NULL,
    subject text NOT NULL,
    detail  jsonb NOT NULL DEFAULT '{}'::jsonb
);

CREATE FUNCTION blank_core.refuse_audit_log_change() RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'the audit log can only be added to';
END
$$;

CREATE TRIGGER audit_log_rows_stay BEFORE UPDATE OR DELETE ON blank_core.audit_log
    FOR EACH ROW EXECUTE FUNCTION blank_core.refuse_audit_log_change();
CREATE TRIGGER audit_log_stays BEFORE TRUNCATE ON blank_core.audit_log
    FOR EACH STATEMENT EXECUTE FUNCTION blank_core.refuse_audit_log_change();
