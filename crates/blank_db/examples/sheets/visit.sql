CREATE FUNCTION org.on_visit(fact jsonb) RETURNS SETOF jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object('card', jsonb_build_object(
               'about', jsonb_build_object('sheet', 'customer', 'key', fact->>'customer'),
               'name', 'Visit', 'plan', 'First thing'))
    UNION ALL
    SELECT jsonb_build_object('card', jsonb_build_object(
               'about', jsonb_build_object('sheet', 'customer', 'key', fact->>'customer'),
               'name', 'Visit', 'plan', 'Second thing'))
$f$;
