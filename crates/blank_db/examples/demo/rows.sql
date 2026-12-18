INSERT INTO org.customers (name) VALUES
    ('Crestline Roof'), ('Redwood Solar'), ('Vanguard Cold Storage'), ('Summit HVAC'),
    ('Ironwood Storage'), ('Kestrel Foods'), ('Bayside Freight'), ('Alder & Finch Dental'),
    ('Marlow Bakery'), ('Harbor Plumbing'), ('Northstar Co.');

INSERT INTO org.leads (customer_id, process, stage, next_step, last_contact, value)
SELECT c.id, v.process::org.process, v.stage, v.next_step, current_date - v.days_ago, v.value
  FROM (VALUES
        ('Crestline Roof',        'Repairs',    'Quote sent',  'Waiting for the signed quote',              2,  6500),
        ('Redwood Solar',         'Commercial', 'Signed',      'Two-crew install, 50% deposit',             2, 18200),
        ('Vanguard Cold Storage', 'Commercial', 'Signed',      'Retrofit, invoice on net 15',               2,  9400),
        ('Summit HVAC',           'Commercial', 'Quote sent',  'Opened quote twice, quiet 4 days',          5, 14500),
        ('Ironwood Storage',      'Commercial', 'Quote sent',  'Quote expires at the end of the month',     8, 22750),
        ('Kestrel Foods',         'Renewals',   'Quote sent',  'No reply in 15 days',                      16,  7800),
        ('Bayside Freight',       'Renewals',   'Talking',     'Asked for a smaller scope',                 3, 11200),
        ('Alder & Finch Dental',  'Repairs',    'New',         'Site visit booked for next week',           4,  3900),
        ('Marlow Bakery',         'Repairs',    'New',         'Call back after 3 pm',                      1,  1850),
        ('Harbor Plumbing',       'Repairs',    'Deposit due', 'Waiting for the $2,000 deposit',            1,  4000)
       ) AS v(customer, process, stage, next_step, days_ago, value)
  JOIN org.customers c ON c.name = v.customer;

-- Earlier work that is already invoiced.
WITH done AS (
    INSERT INTO org.jobs (customer_id, title, owner, price, starts_on, finished_on)
    SELECT c.id, v.title, v.owner, v.price, current_date - v.started, current_date - v.finished
      FROM (VALUES
            ('Northstar Co.',   'November retainer',   'Sarah', 8400, 60, 32),
            ('Summit HVAC',     'Duct seal',           'Dev',   2150, 40, 36),
            ('Bayside Freight', 'Dock roof patch',     'Dev',   6100, 30, 24),
            ('Kestrel Foods',   'Cold room door seal', 'Sarah', 1540, 26, 22),
            ('Northstar Co.',   'December retainer',   'Sarah', 8400, 30, 18)
           ) AS v(customer, title, owner, price, started, finished)
      JOIN org.customers c ON c.name = v.customer
    RETURNING id, customer_id, title, price
)
INSERT INTO org.invoices (number, customer_id, job_id, amount, status, due, paid_on)
SELECT v.number, d.customer_id, d.id, d.price, v.status, current_date + v.due_in,
       CASE WHEN v.status = 'Paid' THEN current_date - 20 END
  FROM (VALUES
        ('November retainer',   1036, 'Paid',  -25),
        ('Duct seal',           1037, 'Paid',  -22),
        ('Dock roof patch',     1038, 'Sent',    5),
        ('Cold room door seal', 1039, 'Sent',    8),
        ('December retainer',   1041, 'Sent',  -14)
       ) AS v(title, number, status, due_in)
  JOIN done d ON d.title = v.title;

-- A deposit invoice that is waiting to be paid.
INSERT INTO org.invoices (number, customer_id, amount, due)
SELECT 1040, c.id, 2000, current_date + 3 FROM org.customers c WHERE c.name = 'Harbor Plumbing';

SELECT setval('org.invoice_numbers', 1041);

-- Finished jobs that have not been invoiced yet.
INSERT INTO org.jobs (customer_id, title, owner, price, starts_on, finished_on)
SELECT c.id, v.title, v.owner, v.price, current_date - v.finished - 2, current_date - v.finished
  FROM (VALUES
        ('Alder & Finch Dental',  'Gutter repair',         'Dev',   1450,  3),
        ('Marlow Bakery',         'Roof inspection',       'Sarah',  380,  3),
        ('Ironwood Storage',      'Flashing replacement',  'Dev',   3900,  4),
        ('Kestrel Foods',         'Leak repair',           'Sarah', 1120,  4),
        ('Redwood Solar',         'Panel mount survey',    'Dev',   2600,  7),
        ('Summit HVAC',           'Curb flashing',         'Sarah', 2250,  7),
        ('Vanguard Cold Storage', 'Seal inspection',       'Dev',   1800,  8),
        ('Bayside Freight',       'Skylight reseal',       'Sarah', 2400,  8),
        ('Harbor Plumbing',       'Vent boot replacement', 'Dev',    650,  9),
        ('Crestline Roof',        'Storm check',           'Sarah',  300,  9),
        ('Northstar Co.',         'Drain clearing',        'Dev',    900, 10),
        ('Alder & Finch Dental',  'Downpipe fix',          'Sarah',  750, 10),
        ('Kestrel Foods',         'Membrane patch',        'Dev',   4200, 11),
        ('Ironwood Storage',      'Gutter guard fit',      'Sarah', 5700, 11)
       ) AS v(customer, title, owner, price, finished)
  JOIN org.customers c ON c.name = v.customer
 ORDER BY v.finished, v.price DESC;

-- The price book: twelve materials, each in ten colours and ten lines.
INSERT INTO org.materials (name, supplier, unit, in_stock, price)
SELECT format('%s, %s, %s', kind.name, colour.name, line.name),
       (ARRAY['Atlas Supply', 'Northgate', 'Keystone Metal', 'Harbor Roofing'])
           [(1 + (kind.place + colour.place) % 4)::int],
       kind.unit,
       ((kind.place * 7 + colour.place * 13 + line.place * 5) % 60)::int,
       round(kind.price * (1 + line.place * 0.08) + colour.place * 0.35, 2)
  FROM (VALUES
        (1,  'Architectural shingle', 'Bundle', 38.50),
        (2,  'Three-tab shingle',     'Bundle', 29.00),
        (3,  'Ridge cap',             'Bundle', 54.00),
        (4,  'Drip edge',             'Length',  9.80),
        (5,  'Step flashing',         'Box',    41.00),
        (6,  'Valley flashing',       'Roll',   62.00),
        (7,  'Gutter section',        'Length', 14.20),
        (8,  'Downpipe',              'Length', 12.60),
        (9,  'Gutter guard',          'Length',  8.40),
        (10, 'Underlayment',          'Roll',   88.00),
        (11, 'Roof vent',             'Each',   23.50),
        (12, 'Pipe boot',             'Each',   11.90)
       ) AS kind(place, name, unit, price)
 CROSS JOIN unnest(ARRAY['Charcoal', 'Slate', 'Weathered wood', 'Driftwood', 'Onyx', 'Pewter',
                         'Terracotta', 'Forest', 'Sand', 'White'])
            WITH ORDINALITY AS colour(name, place)
 CROSS JOIN unnest(ARRAY['Classic', 'Classic Plus', 'Heritage', 'Heritage Plus', 'Storm',
                         'Storm Plus', 'Coastal', 'Coastal Plus', 'Summit', 'Summit Plus'])
            WITH ORDINALITY AS line(name, place);
