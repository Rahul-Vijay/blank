-- Jobs over $15,000 take a 40% deposit: the deposit is invoiced within a week, the rest when the job starts.
CREATE OR REPLACE FUNCTION org.on_quote_signed(fact jsonb) RETURNS SETOF jsonb LANGUAGE plpgsql STABLE AS $f$
DECLARE
    c       org.customers;
    lead    org.leads;
    amount  numeric := (fact->>'amount')::numeric;
    starts  date := (fact->>'starts_on')::date;
    day     text := to_char((fact->>'starts_on')::date, 'Mon FMDD');
    deposit numeric := CASE WHEN (fact->>'amount')::numeric > 15000
                            THEN round((fact->>'amount')::numeric * 0.40, 2) END;
    pay_by  date := current_date + 7;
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
            'starts_on', starts, 'promised', coalesce(fact->'promised', '[]'::jsonb))));
    IF deposit IS NULL THEN
        changes := changes || jsonb_build_array(
            jsonb_build_object('op', 'insert', 'table', 'invoices', 'row', jsonb_build_object(
                'customer_id', c.id, 'job_id', jsonb_build_object('$ref', 'job.id'),
                'amount', amount, 'due', starts)));
    ELSE
        changes := changes || jsonb_build_array(
            jsonb_build_object('op', 'insert', 'table', 'invoices', 'row', jsonb_build_object(
                'customer_id', c.id, 'job_id', jsonb_build_object('$ref', 'job.id'),
                'amount', deposit, 'due', pay_by)),
            jsonb_build_object('op', 'insert', 'table', 'invoices', 'row', jsonb_build_object(
                'customer_id', c.id, 'job_id', jsonb_build_object('$ref', 'job.id'),
                'amount', amount - deposit, 'due', starts)));
    END IF;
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
            'plan', CASE WHEN deposit IS NULL
                         THEN format('Start the job on %s with %s. Send an invoice for %s.',
                                     day, fact->>'owner', org.money(amount))
                         ELSE format('Start the job on %s with %s. Send an invoice for the %s deposit now and one for %s when the job starts.',
                                     day, fact->>'owner', org.money(deposit), org.money(amount - deposit)) END,
            'done', CASE WHEN deposit IS NULL
                         THEN format('Job starts %s with %s. Invoice sent.', day, fact->>'owner')
                         ELSE format('Job starts %s with %s. Deposit invoice sent.', day, fact->>'owner') END,
            'facts', jsonb_build_array(
                         jsonb_build_object('label', 'Starts', 'value', day),
                         jsonb_build_object('label', 'Owner', 'value', fact->>'owner'))
                     || coalesce((SELECT jsonb_agg(jsonb_build_object('label', 'Promised', 'value', p.value))
                                    FROM jsonb_array_elements_text(coalesce(fact->'promised', '[]'::jsonb)) AS p),
                                 '[]'::jsonb)
                     || CASE WHEN deposit IS NULL
                             THEN jsonb_build_array(jsonb_build_object(
                                      'label', 'Invoice', 'value', org.money(amount) || ', due ' || day))
                             ELSE jsonb_build_array(
                                      jsonb_build_object('label', 'Deposit', 'value',
                                          org.money(deposit) || ', due ' || to_char(pay_by, 'Mon FMDD')),
                                      jsonb_build_object('label', 'Invoice', 'value',
                                          org.money(amount - deposit) || ', due ' || day)) END),
        'changes', changes);
END $f$;
