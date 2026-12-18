-- What was captured about one thing: the words on every proposal whose card says it is
-- about it ("about": {"sheet": "customer", "key": "12"}), newest first. A fact that
-- prepared several proposals counts once.
CREATE FUNCTION blank_core.memory(kind text, key text)
RETURNS TABLE (day text, source text, quote jsonb)
LANGUAGE sql
STABLE
AS $$
    SELECT m.day, m.source, m.quote
      FROM (SELECT DISTINCT ON (coalesce(p.fact_id, -p.id))
                   p.id, p.created_at,
                   to_char(p.created_at, CASE WHEN date_part('year', p.created_at) = date_part('year', current_date)
                                              THEN 'Mon FMDD' ELSE 'Mon FMDD, YYYY' END) AS day,
                   coalesce(p.card->>'source', '') AS source,
                   p.card->'quote' AS quote
              FROM blank_core.proposals p
             WHERE p.card->'about'->>'sheet' = kind
               AND p.card->'about'->>'key' = key
               AND CASE WHEN jsonb_typeof(p.card->'quote') = 'array'
                        THEN jsonb_array_length(p.card->'quote') > 0 ELSE false END
             ORDER BY coalesce(p.fact_id, -p.id), p.id) m
     ORDER BY m.created_at DESC, m.id DESC
     LIMIT 50
$$;

REVOKE ALL ON FUNCTION blank_core.memory(text, text) FROM PUBLIC;
