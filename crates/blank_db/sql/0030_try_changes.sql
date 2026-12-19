-- Row changes can be tried before a person is asked to approve them. The trial applies
-- the list the way approving would, and takes everything back again.

-- Tries a list of row changes for blank.apply_changes and keeps none of them. NULL when
-- they can be applied as the workspace stands, otherwise why they cannot. A number that
-- a sequence gave out during the trial is given back, so trying leaves no gap in the
-- numbers. Blank lets nothing else write to the workspace while it tries.
CREATE FUNCTION blank.try_changes(changes jsonb) RETURNS text
LANGUAGE plpgsql
AS $$
DECLARE
    counted jsonb;
    s       record;
    why     text;
    detail  text;
BEGIN
    IF current_user <> 'org' THEN
        RAISE EXCEPTION 'blank.try_changes is only for role org';
    END IF;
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
$$;

REVOKE ALL ON FUNCTION blank.try_changes(jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.try_changes(jsonb) TO org;
