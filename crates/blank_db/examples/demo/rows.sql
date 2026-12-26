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
    INSERT INTO org.jobs (customer_id, title, owner, price, starts_on, ends_on, finished_on)
    SELECT c.id, v.title, v.owner, v.price, current_date - v.started + time '8:00',
           current_date - v.finished + time '16:00', current_date - v.finished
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
INSERT INTO org.jobs (customer_id, title, owner, price, starts_on, ends_on, finished_on)
SELECT c.id, v.title, v.owner, v.price, current_date - v.finished - 2 + time '8:30',
       current_date - v.finished + time '15:00', current_date - v.finished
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

-- Planned work: some over several days, some a few hours of one day, over last
-- month, this month and the next two, with overlaps in a week.
INSERT INTO org.jobs (customer_id, title, owner, price, starts_on, ends_on)
SELECT c.id, v.title, v.owner, v.price,
       (date_trunc('month', current_date) + make_interval(months => v.sm))::date + v.sd + v.st,
       (date_trunc('month', current_date) + make_interval(months => v.em))::date + v.ed + v.et
  FROM (VALUES
        ('Ironwood Storage',      'Skylight survey',            'Dev',    450.00, -1,  6, time '9:00',  -1,  6, time '10:30'),
        ('Kestrel Foods',         'Roof replacement',           'Sarah', 12800.00, -1, 12, time '8:00',  -1, 15, time '16:00'),
        ('Summit HVAC',           'Vent boot check',            'Dev',    380.00, -1, 22, time '13:00', -1, 22, time '14:30'),
        ('Vanguard Cold Storage', 'Cold room roof',             'Sarah', 15600.00,  0,  8, time '8:00',   0, 11, time '16:00'),
        ('Vanguard Cold Storage', 'Flashing visit',             'Dev',    620.00,  0, 12, time '9:00',   0, 12, time '10:30'),
        ('Vanguard Cold Storage', 'Roof membrane patch',        'Sarah', 3400.00,  0, 13, time '8:00',   0, 14, time '15:00'),
        ('Bayside Freight',       'Dock gutter visit',          'Dev',    540.00,  0, 13, time '9:00',   0, 13, time '10:30'),
        ('Redwood Solar',         'Panel mount flashing',       'Dev',   2900.00,  0, 14, time '8:00',   0, 16, time '16:00'),
        ('Vanguard Cold Storage', 'Roof walk-through',          'Sarah',   310.00,  0, 16, time '8:00',   0, 17, time '16:00'),
        ('Northstar Co.',         'Roof strip',                 'Sarah', 9800.00,  1,  4, time '8:00',   1,  7, time '16:00'),
        ('Northstar Co.',         'Ridge caps',                 'Sarah', 2400.00,  1,  7, time '9:00',   1,  8, time '12:00'),
        ('Summit HVAC',           'Curb flashing visit',        'Dev',    520.00,  1, 12, time '9:00',   1, 12, time '10:30'),
        ('Northstar Co.',         'Valley flashing',            'Sarah', 3150.00,  1,  9, time '8:00',   1, 10, time '15:00'),
        ('Northstar Co.',         'Gutter run',                 'Dev',   1800.00,  1, 12, time '8:00',   1, 13, time '16:00'),
        ('Alder & Finch Dental',  'Gutter repair visit',       'Dev',   1450.00,  2,  3, time '8:00',   2,  5, time '16:00'),
        ('Marlow Bakery',         'Bakery roof survey',        'Sarah',   380.00,  2, 18, time '9:00',   2, 18, time '10:30'),
        ('Harbor Plumbing',       'Pipe boot visit',            'Dev',    290.00,  2, 20, time '8:00',   2, 20, time '11:00'),
        ('Crestline Roof',        'Chimney flashing',           'Sarah', 2200.00,  2, 24, time '8:00',   2, 26, time '16:00')
       ) AS v(customer, title, owner, price, sm, sd, st, em, ed, et)
  JOIN org.customers c ON c.name = v.customer;

-- Two chains of jobs that follow one another; the second starts before the first ends.
UPDATE org.jobs b SET after_job_id = a.id FROM org.jobs a
 WHERE (b.title, a.title) IN (
       VALUES ('Ridge caps', 'Roof strip'),
              ('Valley flashing', 'Ridge caps'),
              ('Gutter run', 'Valley flashing'),
              ('Flashing visit', 'Cold room roof'),
              ('Roof membrane patch', 'Flashing visit'),
              ('Roof walk-through', 'Roof membrane patch'));

-- A few jobs have no start yet.
INSERT INTO org.jobs (customer_id, title, owner, price)
SELECT c.id, v.title, v.owner, v.price
  FROM (VALUES
        ('Redwood Solar', 'Chimney flashing quote',   'Dev',    740.00),
        ('Summit HVAC',   'Warehouse vent quote',     'Sarah', 1650.00),
        ('Marlow Bakery', 'Skylight quote',           'Dev',    930.00)
       ) AS v(customer, title, owner, price)
  JOIN org.customers c ON c.name = v.customer;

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
