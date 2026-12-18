CREATE VIEW org.linked_leads AS SELECT c.name AS "Customer", l.stage AS "Stage", l.customer_id AS customer_id, l.id AS lead_id FROM org.leads l JOIN org.customers c ON c.id = l.customer_id ORDER BY l.id;
COMMENT ON VIEW org.linked_leads IS '{"list": {"name": "Linked", "order": 9, "links": {"Customer": {"sheet": "customer", "key": "customer_id"}, "Stage": {"sheet": "stage", "key": "lead_id"}}}}';
CREATE FUNCTION org.sheet_customer(key text) RETURNS jsonb LANGUAGE sql STABLE AS $f$ SELECT jsonb_build_object('title', c.name) FROM org.customers c WHERE c.id::text = key $f$;
