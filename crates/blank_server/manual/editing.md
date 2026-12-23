# What a person changes by hand

A person does not ask you for every small thing. They click a value and change it,
add a row, delete one. That happens at once, without you and without Today, and they
can undo it.

They can do it only where a list or a sheet says which table and which column a shown
value comes from. A list or a sheet that does not say so can only be looked at. So say
it in every list and every sheet you make, in the same change that makes them.

A change by hand runs as the person who makes it, with their own rights. Every check,
trigger and rule of the table holds for it, exactly as for a row you prepare.

## In a list

The list's comment names the table behind a row and the column behind each value:

```sql
CREATE VIEW org.job_list WITH (security_invoker = true) AS
SELECT j.title AS "Job", c.name AS "Customer", j.starts_on AS "Starts",
       j.price AS "Price", j.stage AS "Stage",
       j.id AS job_id, j.customer_id AS customer_id
  FROM org.jobs j LEFT JOIN org.customers c ON c.id = j.customer_id
 ORDER BY j.starts_on DESC NULLS LAST, j.id DESC;
COMMENT ON VIEW org.job_list IS
    '{"list": {"name": "Jobs", "order": 2,
               "formats": {"Price": "FM$999,999,990"},
               "links": {"Job": {"sheet": "job", "key": "job_id"},
                         "Customer": {"sheet": "customer", "key": "customer_id"}},
               "rows": {"table": "jobs", "key": {"id": "job_id"}},
               "edit": {"Job": "title",
                        "Customer": {"column": "customer_id", "label": "name"},
                        "Starts": "starts_on",
                        "Price": {"column": "price", "as": "money"},
                        "Stage": "stage"}}}';
```

- `"rows"`: the table a row of the list is, without `org.`, and under `"key"` each
  column of that table's primary key with the column of the view that holds it. The
  view must carry the key. A view column that is only named here is not shown.
  Without `"rows"` nothing in the list can be changed by hand.
- `"edit"`: for a column the list shows, the table column it writes. The short form is
  the column's name: `"Starts": "starts_on"`. The long form is an object with
  `"column"` and what the next section allows.
- `"add"` and `"delete"`: whether a person may add a row and delete one. Both are true
  once `"rows"` is there. Write `"delete": false` for things that must never be thrown
  away, such as an invoice that was sent.

Leave out of `"edit"` whatever the workspace works out by itself: a total, a count, a
balance, a status a rule sets. A person must not type over those.

A column named as the list's `"scope"` is not shown, so it cannot be changed in the
list. Give it an edit on the sheet.

## What a person gets to change a value

Blank chooses from the table column's own type. The long form of `"edit"` can say more:

- Text: one line of text. `"as": "long_text"` gives room for several lines.
  `"as": "email"`, `"phone"` or `"web"` makes the value something to click. With
  `"choices": ["Low", "Medium", "High"]` the person picks one of those words.
- A file: a text column with `"as": "file"`. Blank shows the file's name and fills the
  value when a person adds a file on the record. Never write a value into a file column by
  hand. The one exception is a file you made yourself (the topic `files`). Leave it
  nullable so a row can be added without it; the new-row form leaves file fields out.
- A whole number or a `numeric`: a number. `"as": "money"` for an amount.
  `"as": "percent"` for a share of a hundred, kept as the figure a person reads: 15
  means 15%.
- A `date`: a day, picked from a small calendar. A `timestamptz`: a day and a time.
- A `boolean`: a tick.
- An enum: a pick from its values, in their order. This is the best kind for a stage or
  a status.
- A column that `REFERENCES` another table: a pick from that table's rows. `"label"`
  names the column of the other table that shows each row, such as `"name"`. Without
  it Blank shows the other table's first text column. The list shows the name through
  its join; the edit writes the id.

## Adding a row

A person who adds a row fills in the columns that `"edit"` names, and nothing else. So
name every column the table needs: each one that is `NOT NULL` and has no default and
no identity. A needed column that is missing from `"edit"` means nobody can add a row
by hand. Give a column a default where one makes sense, such as a first stage or
today's date, so that a new row needs little typing.

### Laying out the new-row form

Where the fields of a list's new-row form stand is yours to decide too. A list
with no form layout keeps the app's default: its fields stand under the list's
columns. Give `"form"` inside the list's `"layout"` object (see the guide on
`lists`) to arrange them in your own rows:

```sql
COMMENT ON VIEW org.job_list IS
    '{"list": {"name": "Jobs", "order": 2,
               "rows": {"table": "jobs", "key": {"id": "job_id"}},
               "edit": {"Job": "title",
                        "Customer": {"column": "customer_id", "label": "name"},
                        "Starts": "starts_on",
                        "Price": {"column": "price", "as": "money"},
                        "Stage": "stage"},
               "layout": {"form": [
                   [{"column": "Job", "grow": 2},
                    {"column": "Starts", "width": 140}],
                   [{"column": "Customer", "grow": 1},
                    {"column": "Price", "width": 120},
                    {"column": "Stage", "grow": 1}]]}}}';
```

- `"form"`: a list of rows, drawn top to bottom. Each row is a list of fields,
  drawn left to right. A field names the column it edits with `"column"`, using
  the column's name in the list's view (the same name `"edit"` uses).
- `"width"`: a fixed width in pixels. `"grow"`: the field's share of what the
  fixed fields in its row leave over. A field with neither takes an equal share
  of the room, `"grow": 1`. When the fixed widths in a row do not fit the
  window, its fields wrap onto the next line in order.
- `"lines"`: for a field declared `"as": "long_text"`, how many lines it has,
  such as `{"column": "Notes", "grow": 2, "lines": 3}`.
- `"label"`: the words above the field. Without it the field shows the column's
  own name.

With a form layout the form is no longer tied to the columns above it: each
field shows its label above it in small quiet text, and the buttons stay at the
bottom right. A field a person may fill in that you leave out of your rows still
appears after them, sharing the room evenly. A bad value is ignored for that
field and the rest is drawn.

## On a sheet

The sheet's function says which row the sheet is about, and gives each field that can
be changed an `"edit"` of the same two forms:

```sql
CREATE FUNCTION org.sheet_job(key text) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
DECLARE
    j org.jobs;
    c org.customers;
BEGIN
    IF key !~ '^[0-9]{1,18}$' THEN
        RETURN NULL;
    END IF;
    SELECT * INTO j FROM org.jobs WHERE id = key::bigint;
    IF NOT FOUND THEN
        RETURN NULL;
    END IF;
    SELECT * INTO c FROM org.customers WHERE id = j.customer_id;
    RETURN jsonb_build_object(
        'title', j.title,
        'sub', 'Job for ' || c.name,
        'row', jsonb_build_object('table', 'jobs',
                                  'key', jsonb_build_object('id', j.id)),
        'fields', jsonb_build_array(
            jsonb_build_object('label', 'Stage', 'value', j.stage::text,
                               'edit', 'stage'),
            jsonb_build_object('label', 'Customer', 'value', c.name,
                               'sheet', 'customer', 'key', c.id::text,
                               'edit', jsonb_build_object('column', 'customer_id',
                                                          'label', 'name')),
            jsonb_build_object('label', 'Starts',
                               'value', coalesce(to_char(j.starts_on, 'FMMon FMDD, YYYY'), ''),
                               'edit', 'starts_on'),
            jsonb_build_object('label', 'Price',
                               'value', coalesce(to_char(j.price, 'FM$999,999,990'), ''),
                               'edit', jsonb_build_object('column', 'price',
                                                          'as', 'money'))));
END $f$;
```

- `"row"`: the table, without `org.`, and the row's primary key with its values.
- `"edit"` on a field: the table column the field writes, in the short or the long
  form. `"value"` stays text made ready to read. Blank reads the stored value itself
  when the person starts to change it.
- A field with an `"edit"` is shown even when its value is empty, so the person can
  fill it in.
- For a file column, give the stored value itself as the field's `"value"`, such as
  `coalesce(j.contract, '')`; Blank shows the file's name from it.
- A status or a stage that a person will want to change is a field of its own with an
  `"edit"`. Words in `"sub"` cannot be clicked: a status that stands only there cannot
  be changed by hand.
- Put on the sheet every column a person may change, also the ones the list has no
  room for, such as notes.

## Rules still hold

When a check of yours refuses a change by hand, the person sees its message beside the
value they tried to change. Write every such message for them: one plain sentence, no
table or column names.

## When the structure changes

A new column is not done until a person can change it. In the change that adds a
column, add it to the list's view and its `"edit"`, and to the sheet's fields with an
`"edit"`. When you alter a list or a sheet that was made without `"rows"` or `"row"`,
add them in that change.
