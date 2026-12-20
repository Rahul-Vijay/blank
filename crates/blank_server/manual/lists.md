# Lists

A list is a table or a view in `org` whose comment says so, as JSON:

```sql
COMMENT ON VIEW org.job_list IS '{"list": {"name": "Jobs", "order": 2}}';
```

Make a view for a list, not the bare table. The view names its columns the way people
read them, brings in the names of related things, and sorts the rows. Every view runs
with the rights of whoever reads it, and joins with `LEFT JOIN`, so that a person sees
every row of theirs even when they may not see what it links to (the guide on `people`):

```sql
CREATE VIEW org.job_list WITH (security_invoker = true) AS
SELECT j.title AS "Job", c.name AS "Customer", j.starts_on AS "Starts",
       j.price AS "Price", j.stage AS "Stage",
       j.id AS job_id, j.customer_id AS customer_id
  FROM org.jobs j LEFT JOIN org.customers c ON c.id = j.customer_id
 ORDER BY j.starts_on DESC NULLS LAST, j.id DESC;
COMMENT ON VIEW org.job_list IS
    '{"list": {"name": "Jobs", "order": 2, "scope": "Stage", "aside": "job_aside",
               "formats": {"Price": "FM$999,999,990"},
               "links": {"Job": {"sheet": "job", "key": "job_id"},
                         "Customer": {"sheet": "customer", "key": "customer_id"}}}}';
```

## What the window shows

- Every column in the view's order, under the column's own name. Name columns in
  sentence case, in double quotes: `"Next step"`.
- The rows in the order the view gives them, so end the view with `ORDER BY`.
- Numbers with digit grouping: 12,400. Give money a format of its own, or 1200.50
  shows as 1,200.5.
- Days as Dec 19, or Dec 19, 2025 in another year. Moments as Dec 19, 9:12 am.
- Anything else as its text. A true or false column shows the words true and false:
  write the word people should read, `CASE WHEN paid THEN 'Paid' ELSE 'Open' END`.

A person can rename, hide and reorder a list's columns for themselves. That changes
only what they see, never the view. A request says so when it matters: `"Assigned
to" is shown as "Owner"`. When the person names a column you do not find, look for
it there. Do not rename the view's column to match unless they ask for that.

## Settings

All are optional, inside `{"list": {...}}`.

- `"name"`: what the top bar calls the list. Without it, the view's own name.
- `"order"`: a number. Lists stand in the top bar lowest first.
- `"formats"`: a `to_char` pattern for a number or date column, by column name:
  `"FM$999,999,990"` writes whole dollars, `"FM$999,999,990.00"` writes the cents too.
- `"links"`: the cells that open a sheet. `{"Customer": {"sheet": "customer", "key":
  "customer_id"}}` makes a cell under Customer open the sheet `customer` for the value
  the same row holds in the column `customer_id`. A column that is only named as a key
  is not shown, so a view can carry ids without showing them. Make the sheet in the
  same change or before: see the guide on `sheets`.
- `"scope"`: the column that splits the list, such as `"Stage"`. That column is not
  shown. Its values are offered beside the list's title with a count each: in the
  order of an enum's values, or by the alphabet for text. At most twelve are offered.
- `"aside"`: the name of a function `org.<name>(scope text)` that returns text. Its one
  line is shown beside the title, as it is: `$312,400 open`. It is called with NULL for
  the whole list, and with a scope's value for that part of it:

```sql
CREATE FUNCTION org.job_aside(scope text) RETURNS text LANGUAGE sql STABLE AS $f$
    SELECT to_char(coalesce(sum(j.price), 0), 'FM$999,999,990') || ' in all'
      FROM org.jobs j
     WHERE scope IS NULL OR j.stage::text = scope
$f$;
```

- `"rows"`, `"edit"`, `"add"` and `"delete"`: what a person may change by hand in the
  list. `"rows"` names the table behind a row and `"edit"` the column behind each
  value. Give every list you make both: the guide on `editing` says how.
- `"tiles"`: the name of a function `org.<name>(scope text)` that returns up to four
  figures, shown above the table. The guide on `pages` says how.

## Changing a list

Read the list as it is first: `workspace` with `show` set to the view's name gives the
view and its comment word for word. The down script needs them.

A view whose columns change cannot be altered in place. Drop it and make it again, and
set its comment again in the same script: a view without its comment is no longer a
list.

```sql
DROP VIEW org.job_list;
CREATE VIEW org.job_list WITH (security_invoker = true) AS
SELECT j.title AS "Job", c.name AS "Customer", j.price AS "Price",
       j.id AS job_id, j.customer_id AS customer_id
  FROM org.jobs j LEFT JOIN org.customers c ON c.id = j.customer_id
 ORDER BY j.id DESC;
COMMENT ON VIEW org.job_list IS '{"list": {"name": "Jobs", "order": 2}}';
```

The down script is the same three statements with the old view and the old comment.
