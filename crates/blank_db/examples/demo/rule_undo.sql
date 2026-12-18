-- Back to one invoice for the whole amount when a quote is signed.
CREATE OR REPLACE FUNCTION org.on_quote_signed(fact jsonb) RETURNS SETOF jsonb LANGUAGE plpgsql STABLE AS $f$
DECLARE
    c       org.customers;
    lead    org.leads;
    amount  numeric := (fact->>'amount')::numeric;
    starts  date := (fact->>'starts_on')::date;
    day     text := to_char((fact->>'starts_on')::date, 'Mon FMDD');
    changes jsonb;
BEGIN
    SELECT * INTO c FROM org.customers WHERE name = fact->>'customer';
    IF NOT FOUND THEN
        RETURN NEXT org.held(fact->>'customer', 'Quote signed',
                             'There is no customer with this name yet, so nothing was prepared.');
        RETURN;
    END IF;
    changes := jsonb_build_array(
        jsonb_build_object('op', 'insert', 'table', 'jobs', 'as', 'job', 'row', jsonb_build_object(
            'customer_id', c.id, 'title', fact->>'title', 'owner', fact->>'owner', 'price', amount,
            'starts_on', starts, 'promised', coalesce(fact->'promised', '[]'::jsonb))),
        jsonb_build_object('op', 'insert', 'table', 'invoices', 'row', jsonb_build_object(
            'customer_id', c.id, 'job_id', jsonb_build_object('$ref', 'job.id'),
            'amount', amount, 'due', starts)));
    SELECT l.* INTO lead FROM org.leads l WHERE l.customer_id = c.id ORDER BY l.id DESC LIMIT 1;
    IF FOUND THEN
        changes := changes || jsonb_build_array(jsonb_build_object(
            'op', 'update', 'table', 'leads', 'key', jsonb_build_object('id', lead.id),
            'set', jsonb_build_object('stage', 'Signed', 'next_step', 'Start job on ' || day,
                                      'last_contact', current_date)));
    END IF;
    RETURN NEXT jsonb_build_object(
        'card', jsonb_build_object(
            'about', org.about_customer(c.id),
            'name', c.name, 'meta', 'Quote signed', 'amount', org.money(amount),
            'plan', format('Start the job on %s with %s. Send an invoice for %s.',
                           day, fact->>'owner', org.money(amount)),
            'done', format('Job starts %s with %s. Invoice sent.', day, fact->>'owner'),
            'facts', jsonb_build_array(
                         jsonb_build_object('label', 'Starts', 'value', day),
                         jsonb_build_object('label', 'Owner', 'value', fact->>'owner'))
                     || coalesce((SELECT jsonb_agg(jsonb_build_object('label', 'Promised', 'value', p.value))
                                    FROM jsonb_array_elements_text(coalesce(fact->'promised', '[]'::jsonb)) AS p),
                                 '[]'::jsonb)
                     || jsonb_build_array(jsonb_build_object(
                            'label', 'Invoice', 'value', org.money(amount) || ', due ' || day))),
        'changes', changes);
END $f$;
