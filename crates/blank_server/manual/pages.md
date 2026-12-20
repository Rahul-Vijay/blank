# Pages and blocks

A page is a screen of figures, charts and short lists, named in the top bar after
Today and before the lists. It is for seeing how things stand at a glance. Blank has a
fixed set of blocks. You choose blocks, give each its values and place them. You cannot
draw anything else.

Make a page when the person asks for an overview, a dashboard, a chart, a board or a
calendar. In a first build, add one page named Overview when the business has figures
worth seeing at a glance: what is open, what is owed, what is due. Keep a page small:
two or three rows of blocks. A workspace with nothing to count needs no page.

## A page

A page is a function in `org` with a comment that says so:

```sql
CREATE FUNCTION org.page_overview() RETURNS jsonb
LANGUAGE sql STABLE AS $f$
WITH by_stage AS (
    SELECT e.stage::text AS stage, e.place, count(j.id) AS jobs
      FROM unnest(enum_range(NULL::org.job_stage)) WITH ORDINALITY AS e(stage, place)
      LEFT JOIN org.jobs j ON j.stage = e.stage
     GROUP BY e.stage, e.place)
SELECT jsonb_build_object('rows', jsonb_build_array(
    jsonb_build_array(
        jsonb_build_object(
            'kind', 'number',
            'label', 'Jobs',
            'value', (SELECT to_char(count(*), 'FM999,999,990') FROM org.jobs),
            'opens', jsonb_build_object('list', 'job_list')),
        jsonb_build_object(
            'kind', 'number',
            'label', 'Worth in all',
            'value', (SELECT to_char(coalesce(sum(price), 0), 'FM$999,999,990')
                        FROM org.jobs))),
    jsonb_build_array(
        jsonb_build_object(
            'kind', 'chart',
            'shape', 'bar',
            'title', 'Jobs by stage',
            'labels', (SELECT coalesce(jsonb_agg(stage ORDER BY place), '[]'::jsonb)
                         FROM by_stage),
            'series', jsonb_build_array(jsonb_build_object(
                'name', 'Jobs',
                'values', (SELECT coalesce(jsonb_agg(jobs ORDER BY place), '[]'::jsonb)
                             FROM by_stage)))))))
$f$;
COMMENT ON FUNCTION org.page_overview() IS '{"page": {"name": "Overview", "order": 1}}';
```

- The function is named `org.page_<id>`, takes nothing and returns `jsonb`. The id is
  lowercase letters, digits and underscores, starting with a letter.
- The comment gives the page its `"name"` in the top bar and its `"order"` among the
  pages, lowest first. A function without that comment is not a page.
- It returns `{"rows": [...]}`: one to twelve rows, each a list of one to four blocks.
  Blank puts the blocks of a row side by side, each as wide as the others.
- Blank calls it inside a read-only transaction, every time the page is shown: it reads
  anything in `org` and changes nothing. Mark it `STABLE`, and keep it quick.
- Every text is made ready to read, as on a sheet. Format money and days yourself with
  `to_char`.
- The down script is `DROP FUNCTION org.page_overview();`.

## The blocks

Every block is a JSON object with a `"kind"`.

A number: one figure with its label.

```json
{"kind": "number", "label": "Unpaid", "value": "$4,200", "note": "3 invoices",
 "tone": "bad", "opens": {"list": "invoice_list", "scope": "Open"}}
```

`"value"` is text. `"note"` is one quiet line under it. `"tone"` is `"good"` or
`"bad"` when the figure is plainly one or the other; leave it out otherwise.

Progress: how far along something is.

```json
{"kind": "progress", "label": "Website launch", "done": 3, "of": 8,
 "note": "3 of 8 tasks done"}
```

`"done"` and `"of"` are numbers.

A chart: bars, a line, or shares of a whole.

```json
{"kind": "chart", "shape": "bar", "title": "Leads by week",
 "labels": ["Dec 1", "Dec 8", "Dec 15"],
 "series": [{"name": "New", "values": [3, 5, 4]},
            {"name": "Won", "values": [1, 2, 2]}],
 "format": "FM999,990"}
```

`"shape"` is `"bar"`, `"line"` or `"share"`. Every series has one number for each
label. A `"share"` chart shows the first series only. `"format"` is a `to_char`
pattern for the figures. Use a bar for a few things side by side, a line for something
over time, a share for the parts of one whole. No more than twelve labels.

Rows: a short list, such as what is due this week.

```json
{"kind": "rows", "title": "Due this week",
 "rows": [{"name": "Roof repair", "detail": "Crestline Roof", "amount": "Dec 23",
           "sheet": "job", "key": "31"}],
 "opens": {"list": "job_list"}}
```

A row is written as in a sheet's group. Give at most ten rows; `"opens"` leads to the
rest.

A board: things as cards, in one column for each step.

```json
{"kind": "board", "title": "Jobs",
 "columns": [{"name": "New", "value": "New",
              "cards": [{"name": "Roof repair", "detail": "Crestline Roof",
                         "amount": "$6,500", "sheet": "job", "key": "31",
                         "row": {"id": 31}}]},
             {"name": "Won", "value": "Won", "cards": []}],
 "move": {"table": "jobs", "column": "stage"}}
```

Give every step a column, also an empty one, in the order of the steps. A card's
`"row"` is the primary key of its table row. With `"move"`, a person can move a card to
another column: Blank then sets the named column of that row to the `"value"` of the
column the card lands in. That is a change by hand, so the rules of the table hold.
Leave `"move"` out when a status must not be set by hand.

A calendar: things by their day.

```json
{"kind": "calendar", "title": "Jobs starting",
 "items": [{"day": "2026-12-23", "name": "Roof repair", "detail": "Crestline Roof",
            "sheet": "job", "key": "31"}]}
```

`"day"` is `YYYY-MM-DD`. Give the items of the last month and the next three.

Text: a heading, a few words, or both.

```json
{"kind": "text", "heading": "This month", "body": "Figures count jobs that have started."}
```

An action: a button. The guide on `actions` says what stands behind it.

```json
{"kind": "action", "label": "New lead", "act": "new_lead",
 "ask": [{"name": "name", "label": "Name", "kind": "text", "required": true}]}
```

`"opens"`, where a block has it, is what a click on the block shows: a list, as
`{"list": "job_list"}` with an optional `"scope"`, or a sheet, as
`{"sheet": "job", "key": "31"}`. The list is named by its view.

A block that cannot be read is left out, and the rest of the page is shown.

## Figures above a list

A list can show up to four `number` or `progress` blocks above its table. Its comment
names the function that gives them, beside its other settings:

```sql
CREATE FUNCTION org.job_tiles(scope text) RETURNS jsonb LANGUAGE sql STABLE AS $f$
    SELECT jsonb_build_array(
        jsonb_build_object('kind', 'number', 'label', 'Jobs',
                           'value', to_char(count(*), 'FM999,999,990')),
        jsonb_build_object('kind', 'number', 'label', 'Worth',
                           'value', to_char(coalesce(sum(j.price), 0), 'FM$999,999,990')))
      FROM org.jobs j
     WHERE scope IS NULL OR j.stage::text = scope
$f$;
COMMENT ON VIEW org.job_list IS '{"list": {"name": "Jobs", "order": 2, "tiles": "job_tiles"}}';
```

It is called like a list's `"aside"`: with NULL for the whole list, and with a scope's
value for that part of it. Setting a comment replaces it, so write the list's other
settings again with it.

## Blocks on a sheet

A sheet's function can return `"blocks"`: a list of `number`, `progress`, `chart` and
`rows` blocks. They are shown between the sheet's fields and its groups. Use them for
what belongs to that one thing: how far a project is, what a customer has spent by
month.

```json
"blocks": [{"kind": "progress", "label": "Tasks", "done": 3, "of": 8}]
```

## What to tell the person

A page is structure: make it with `try_change` and `propose_change`. On its card, name
the page and say in a few words what it shows.
