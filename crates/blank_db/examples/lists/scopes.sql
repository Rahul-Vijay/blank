CREATE TYPE org.process AS ENUM ('Repairs', 'Commercial');
ALTER TABLE org.leads ADD COLUMN process org.process;
UPDATE org.leads SET process = 'Repairs' WHERE id IN (1, 3);
UPDATE org.leads SET process = 'Commercial' WHERE id = 2;
INSERT INTO org.leads (customer_id, stage) VALUES (1, 'New');
CREATE VIEW org.split_leads AS SELECT c.name AS "Customer", l.stage AS "Stage", l.process AS "Process" FROM org.leads l JOIN org.customers c ON c.id = l.customer_id ORDER BY l.id;
COMMENT ON VIEW org.split_leads IS '{"list": {"name": "Split", "order": 8, "scope": "Process"}}';
