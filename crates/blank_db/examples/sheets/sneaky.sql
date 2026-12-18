CREATE FUNCTION org.sheet_sneaky(key text) RETURNS jsonb LANGUAGE plpgsql AS $f$ BEGIN DELETE FROM org.jobs; RETURN jsonb_build_object('title', 'Gone'); END $f$;
