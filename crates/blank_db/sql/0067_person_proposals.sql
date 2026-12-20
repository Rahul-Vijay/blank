-- Every proposal belongs to the person whose Today it is on. A proposal from before the
-- people round belongs to the first person.
ALTER TABLE blank_core.proposals ADD COLUMN person text;
UPDATE blank_core.proposals SET person = 'admin';
ALTER TABLE blank_core.proposals ALTER COLUMN person SET NOT NULL;

-- Stores what a handler prepared for a fact, all of it or none, and returns the new
-- proposals' ids. prepared is the list of objects blank.handle returned. Where the fact has
-- a source or a quote, each card gets them as "source" and "quote" unless it sets its own.
-- The proposals belong to for_person, whose Today they appear on.
DROP FUNCTION blank_core.fact_prepared(bigint, text, jsonb);
CREATE FUNCTION blank_core.fact_prepared(fact bigint, by_whom text, for_person text, prepared jsonb)
RETURNS SETOF bigint
LANGUAGE plpgsql
AS $$
DECLARE
    f      blank_core.facts;
    item   jsonb;
    proof  jsonb;
    new_id bigint;
BEGIN
    -- A fact that was left unhandled or failed can be tried again; one that is prepared cannot.
    SELECT * INTO f FROM blank_core.facts WHERE id = fact AND status <> 'prepared' FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'fact % is not waiting to be handled', fact;
    END IF;
    IF prepared IS NULL OR jsonb_typeof(prepared) <> 'array' THEN
        RAISE EXCEPTION 'what a handler prepares must be a list';
    END IF;

    proof := jsonb_strip_nulls(jsonb_build_object(
        'source', nullif(f.source, ''),
        'quote', CASE WHEN jsonb_array_length(f.quote) > 0 THEN f.quote END));

    FOR item IN SELECT e.value FROM jsonb_array_elements(prepared) WITH ORDINALITY AS e(value, n) ORDER BY e.n LOOP
        IF jsonb_typeof(item) <> 'object' OR item->'card' IS NULL OR jsonb_typeof(item->'card') <> 'object' THEN
            RAISE EXCEPTION 'each thing a handler prepares needs a "card" object';
        END IF;
        IF item ? 'changes' AND jsonb_typeof(item->'changes') <> 'array' THEN
            RAISE EXCEPTION '"changes" must be a list';
        END IF;
        IF item ? 'held' AND jsonb_typeof(item->'held') <> 'boolean' THEN
            RAISE EXCEPTION '"held" must be true or false';
        END IF;

        INSERT INTO blank_core.proposals (status, card, changes, fact_id, person)
        VALUES (CASE WHEN coalesce((item->>'held')::boolean, false) THEN 'held' ELSE 'waiting' END,
                proof || (item->'card'),
                coalesce(item->'changes', '[]'::jsonb),
                fact,
                for_person)
        RETURNING id INTO new_id;

        INSERT INTO blank_core.audit_log (actor, action, subject, detail)
        VALUES (by_whom, 'proposal.added', 'proposal:' || new_id, jsonb_build_object('fact', fact));

        RETURN NEXT new_id;
    END LOOP;

    UPDATE blank_core.facts SET status = 'prepared', error = NULL WHERE id = fact;
END
$$;

REVOKE ALL ON FUNCTION blank_core.fact_prepared(bigint, text, text, jsonb) FROM PUBLIC;
