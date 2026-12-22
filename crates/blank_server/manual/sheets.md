# Sheets

A sheet is everything about one thing: a customer, a job, an invoice. The workspace
builds it with a function of its own:

```sql
org.sheet_<kind>(key text) RETURNS jsonb
```

The kind is lowercase letters, digits and underscores, starting with a letter:
`customer`, `job`, `purchase_order`. The function returns one JSON object, or NULL when
there is no such thing:

```json
{"title": "Northstar Co.",
 "sub": "Customer since January 2026",
 "fields": [{"label": "Phone", "value": "(512) 555-0142"},
            {"label": "Looked after by", "value": "Dana", "sheet": "person", "key": "4"}],
 "groups": [{"name": "Jobs",
             "rows": [{"name": "December retainer", "detail": "3 of 4 milestones done",
                       "amount": "Due Dec 22", "sheet": "job", "key": "31"}]}]}
```

- `"title"`: the thing's name. It is required. `"sub"`: one quiet line under it.
- `"fields"`: labels and values. A field with `"sheet"` and `"key"` opens that sheet.
  A field whose value is empty is left out.
- `"groups"`: related things under a heading, one row each, with `"name"`, `"detail"`
  and `"amount"`. The amount is any short text for the right-hand side, not only money.
  A row with `"sheet"` and `"key"` opens that sheet.
- `"row"`, and `"edit"` on a field: what a person may change by hand on the sheet.
  `"row"` names the table row the sheet is about, and a field's `"edit"` the column it
  writes. Give every sheet you make both: the guide on `editing` says how. A field with
  an `"edit"` is shown even when its value is empty.
- `"blocks"`: figures, a chart or a short list about this one thing, shown between the
  fields and the groups. The guide on `pages` says how.
- `"actions"`: buttons for the steps a person takes with this thing. The guide on
  `actions` says how.
- Every value is text made ready to read. Format money and days yourself with
  `to_char`.
- The key arrives as text. A key that cannot be one must give NULL, never an error.

Blank calls the function inside a read-only transaction: it reads anything in `org` and
changes nothing. Mark it `STABLE`.

```sql
CREATE FUNCTION org.sheet_customer(key text) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
DECLARE
    c org.customers;
BEGIN
    IF key !~ '^[0-9]{1,18}$' THEN
        RETURN NULL;
    END IF;
    SELECT * INTO c FROM org.customers WHERE id = key::bigint;
    IF NOT FOUND THEN
        RETURN NULL;
    END IF;
    RETURN jsonb_build_object(
        'title', c.name,
        'sub', 'Customer since ' || to_char(c.created_on, 'FMMonth YYYY'),
        'fields', jsonb_build_array(
            jsonb_build_object('label', 'Phone', 'value', coalesce(c.phone, ''))),
        'groups', jsonb_build_array(jsonb_build_object(
            'name', 'Jobs',
            'rows', coalesce((
                SELECT jsonb_agg(jsonb_build_object(
                           'name', j.title,
                           'detail', j.stage::text,
                           'amount', coalesce(to_char(j.price, 'FM$999,999,990'), ''),
                           'sheet', 'job',
                           'key', j.id::text)
                       ORDER BY j.starts_on DESC NULLS LAST, j.id DESC)
                  FROM org.jobs j
                 WHERE j.customer_id = c.id), '[]'::jsonb))));
END $f$;
```

A sheet is reached from a list's `"links"` (the guide on `lists`), from another sheet,
and from a row on Today whose card says what it is about (the guide on `cards`).

Under what the function returns, Blank shows by itself what was captured about the
thing: the source and the words of every row on Today whose card is about it.

## Arranging the record

You decide where the parts of a record sit. Add `"layout"` to what the sheet
function returns: a list of rows, each a list of parts side by side. A part is
`"fields"` (a block of fields), `"group"` (a group of linked rows, with its
`"name"`), `"actions"` (the action buttons), `"history"` or `"memory"`. Give a
part `"width"` in pixels or `"grow"` for its share of what the fixed widths
leave over. With neither it takes one share. When fixed widths do not fit, the
parts wrap onto the next line in order. A part of the body you leave out is not
shown; the action buttons stay above the body unless you name `"actions"` in
the layout. The title, the line under it and the back link always stay at the
top. Without `"layout"` the record is drawn the plain way: fields in columns,
then groups, and history and memory beside or under them.

A block of fields can have a `"name"` for its heading and `"rows"` of fields.
Each row is a list of field labels, or objects with `"label"` and `"width"` or
`"grow"`. Fields you leave out of the rows are added under the first block of
fields, or under a block with no rows when there is one, in their own order. A
block of fields with no `"rows"` shows its fields in the plain columns.

```json
{"title": "Northstar Co.",
 "fields": [
   {"label": "Phone", "value": "(512) 555-0142"},
   {"label": "Contact", "value": "Mike Alvarez"},
   {"label": "Open balance", "value": "$8,400"}],
 "groups": [
   {"name": "Jobs", "rows": [{"name": "December retainer", "detail": "3 of 4 milestones done", "amount": "Due Dec 22"}]},
   {"name": "Invoices", "rows": [{"name": "1041", "detail": "14 days overdue", "amount": "$8,400"}]}],
 "layout": [
   [{"part": "fields", "name": "Contact details", "grow": 2,
     "rows": [[{"label": "Contact", "grow": 2}, {"label": "Phone", "grow": 1}]]},
    {"part": "group", "name": "Jobs", "grow": 3},
    {"part": "group", "name": "Invoices", "grow": 3}],
   [{"part": "history"}],
   [{"part": "memory"}]
 ]}
```

Here the contact fields take two shares at the left, the two groups take three
shares each beside them, and history and memory run full width under
everything. `Open balance` is left out of the field rows, so it sits under the
contact fields.

## Adding to a group by hand

A group can let a person add to it without asking you. Give the group `"add"`: the list
its rows belong to, and the values every row added here gets by itself.

```json
{"name": "Tasks",
 "add": {"list": "task_list", "set": {"project_id": 3}},
 "rows": [{"name": "Write the launch post", "detail": "To do", "amount": "Dec 23",
           "sheet": "task", "key": "41"}]}
```

`"list"` is the list's view by its name. The person gets that list's own form for a new
row (the guide on `editing`), without the columns that `"set"` names. `"set"` holds columns
of the list's table and their values, so a task added on a project's sheet belongs to that
project. The list must declare `"rows"` and allow adding, or the group offers nothing.
