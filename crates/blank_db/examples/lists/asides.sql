-- What the leads are worth: all of them, or those of one process.
CREATE FUNCTION org.lead_total(scope text) RETURNS text LANGUAGE sql STABLE AS $f$
    SELECT to_char(coalesce(sum(l.value), 0), 'FM$999,999,990') || ' quoted'
      FROM org.leads l
     WHERE scope IS NULL OR l.process::text = scope
$f$;
COMMENT ON VIEW org.split_leads IS '{"list": {"name": "Split", "order": 8, "scope": "Process", "aside": "lead_total"}}';

-- A list that names a function the workspace does not have.
CREATE VIEW org.no_aside AS SELECT 1 AS "N";
COMMENT ON VIEW org.no_aside IS '{"list": {"name": "No aside", "order": 20, "aside": "no_such_function"}}';

-- A list whose function fails.
CREATE FUNCTION org.broken_aside(scope text) RETURNS text LANGUAGE plpgsql AS $f$
BEGIN
    RAISE EXCEPTION 'this line cannot be worked out';
END $f$;
CREATE VIEW org.failing_aside AS SELECT 1 AS "N";
COMMENT ON VIEW org.failing_aside IS '{"list": {"name": "Failing aside", "order": 21, "aside": "broken_aside"}}';

-- A list whose function tries to change something.
CREATE FUNCTION org.greedy_aside(scope text) RETURNS text LANGUAGE plpgsql AS $f$
BEGIN
    UPDATE org.leads SET note = 'changed by an aside';
    RETURN 'changed';
END $f$;
CREATE VIEW org.greedy AS SELECT 1 AS "N";
COMMENT ON VIEW org.greedy IS '{"list": {"name": "Greedy", "order": 22, "aside": "greedy_aside"}}';

-- A list whose function says far too much, with blanks and a line break in it.
CREATE FUNCTION org.wordy_aside(scope text) RETURNS text LANGUAGE sql IMMUTABLE AS $f$
    SELECT '   ' || repeat(E'word \n ', 40)
$f$;
CREATE VIEW org.wordy AS SELECT 1 AS "N";
COMMENT ON VIEW org.wordy IS '{"list": {"name": "Wordy", "order": 23, "aside": "wordy_aside"}}';
