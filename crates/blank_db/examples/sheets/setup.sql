CREATE TABLE org.customers (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL);
CREATE TABLE org.jobs (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, customer_id bigint NOT NULL REFERENCES org.customers (id), title text NOT NULL, price numeric(12,2));
INSERT INTO org.customers (name) VALUES ('First customer'), ('Second customer');
INSERT INTO org.jobs (customer_id, title, price) VALUES (1, 'Roof repair', 1200), (1, 'Gutter clean', 300);
CREATE FUNCTION org.sheet_customer(key text) RETURNS jsonb LANGUAGE plpgsql STABLE AS $f$
DECLARE
    c org.customers;
BEGIN
    SELECT * INTO c FROM org.customers WHERE id::text = key;
    IF NOT FOUND THEN
        RETURN NULL;
    END IF;
    RETURN jsonb_build_object(
        'title', c.name,
        'sub', 'Customer',
        'fields', jsonb_build_array(
            jsonb_build_object('label', 'Jobs', 'value', (SELECT count(*) FROM org.jobs j WHERE j.customer_id = c.id)),
            jsonb_build_object('label', 'Latest job', 'value', 'Gutter clean', 'sheet', 'job', 'key', 2),
            jsonb_build_object('label', 'Account', 'value', 'A-17', 'sheet', 'account', 'key', '17')),
        'groups', jsonb_build_array(jsonb_build_object(
            'name', 'Jobs',
            'rows', (SELECT jsonb_agg(jsonb_build_object('name', j.title, 'detail', 'Done', 'amount', '$' || j.price::int,
                                                         'sheet', 'job', 'key', j.id::text) ORDER BY j.id)
                       FROM org.jobs j WHERE j.customer_id = c.id))));
END $f$;
CREATE FUNCTION org.sheet_job(key text) RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_object('title', j.title, 'sub', 'Job',
                              'fields', jsonb_build_array(jsonb_build_object(
                                  'label', 'Customer', 'value', c.name, 'sheet', 'customer', 'key', c.id::text)))
      FROM org.jobs j JOIN org.customers c ON c.id = j.customer_id WHERE j.id::text = key
$f$;
