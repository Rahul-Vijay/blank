-- A small workspace for checking the map: two tables, a type, a list, a sheet, a rule,
-- a helper and a view that is not a list.
CREATE TYPE org.stage AS ENUM ('New', 'Won');

CREATE TABLE org.customers (
    id   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL UNIQUE
);
COMMENT ON TABLE org.customers IS 'Who the firm sells to.';

CREATE TABLE org.jobs (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    customer_id bigint NOT NULL REFERENCES org.customers (id),
    title       text NOT NULL,
    stage       org.stage NOT NULL DEFAULT 'New',
    price       numeric(12,2) CHECK (price >= 0)
);
COMMENT ON COLUMN org.jobs.price IS 'What was agreed, before tax.';

INSERT INTO org.customers (name) VALUES ('First customer'), ('Second customer');
INSERT INTO org.jobs (customer_id, title, stage, price)
VALUES (1, 'Roof repair', 'Won', 1200), (1, 'Gutter clean', 'New', 300), (2, 'Fence', 'New', NULL);

CREATE VIEW org.job_list AS
SELECT j.title AS "Job", c.name AS "Customer", j.price AS "Price", j.stage AS "Stage",
       j.customer_id AS customer_id
  FROM org.jobs j JOIN org.customers c ON c.id = j.customer_id
 ORDER BY j.id;
COMMENT ON VIEW org.job_list IS
    '{"list": {"name": "Jobs", "order": 1, "scope": "Stage",
               "links": {"Customer": {"sheet": "customer", "key": "customer_id"}}}}';

CREATE FUNCTION org.sheet_customer(key text) RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object('title', c.name, 'sub', 'Customer',
                              'fields', '[]'::jsonb, 'groups', '[]'::jsonb)
      FROM org.customers c WHERE c.id::text = key
$f$;

CREATE FUNCTION org.on_job_won(fact jsonb) RETURNS SETOF jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object('card', jsonb_build_object('name', fact->>'title'),
                              'changes', '[]'::jsonb)
$f$;
COMMENT ON FUNCTION org.on_job_won(jsonb) IS 'Reads title: the job that was won.';

CREATE FUNCTION org.money(amount numeric) RETURNS text LANGUAGE sql IMMUTABLE AS $f$
    SELECT to_char(amount, 'FM$999,999,990')
$f$;

CREATE VIEW org.won_jobs AS
SELECT j.title, j.price FROM org.jobs j WHERE j.stage = 'Won';
