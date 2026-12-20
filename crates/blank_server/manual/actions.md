# Actions

An action is a button for a step the person takes again and again, done the way this
business does it: mark an invoice as paid, turn a lead into a customer, close a job.
One click does it, at once, without you and without Today, and the person can undo it.

Make an action when a step has a fixed outcome and the person will repeat it. Do not
make one for something that happens once, or for a plain change of one value: a value
is changed by hand (the guide on `editing`).

## Writing an action

```sql
org.act_<name>(key text, input jsonb) RETURNS jsonb
```

The function reads and decides. It changes nothing itself: Blank calls it inside a
read-only transaction and then makes the changes it returns. Mark it `STABLE`.

It returns the changes to make and one sentence to show:

```json
{"changes": [{"op": "update", "table": "invoices", "key": {"id": 7},
              "set": {"status": "Paid"}}],
 "said": "Invoice 1041 marked as paid."}
```

or the reason nothing can be done:

```json
{"refused": "This invoice is already paid."}
```

- `"changes"`: row changes, in the shape the guide on `rows` describes. They are
  applied in order, all of them or none, as one change by hand. The checks and rules of
  the tables hold.
- `"said"` and `"refused"`: one plain sentence for the person. No table or column
  names, no ids.
- `key` is the key of the sheet the button stands on, as text, or NULL on a page.
  `input` holds what the button asked the person for.

```sql
CREATE FUNCTION org.act_mark_paid(key text, input jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE AS $f$
DECLARE
    inv org.invoices;
BEGIN
    IF key IS NULL OR key !~ '^[0-9]{1,18}$' THEN
        RETURN jsonb_build_object('refused', 'There is no such invoice.');
    END IF;
    SELECT * INTO inv FROM org.invoices WHERE id = key::bigint;
    IF NOT FOUND THEN
        RETURN jsonb_build_object('refused', 'There is no such invoice.');
    END IF;
    IF inv.status = 'Paid' THEN
        RETURN jsonb_build_object('refused', 'This invoice is already paid.');
    END IF;
    RETURN jsonb_build_object(
        'changes', jsonb_build_array(jsonb_build_object(
            'op', 'update',
            'table', 'invoices',
            'key', jsonb_build_object('id', inv.id),
            'set', jsonb_build_object(
                'status', 'Paid',
                'paid_on', coalesce(nullif(input->>'paid_on', ''), current_date::text)),
            'expect', jsonb_build_object('status', inv.status))),
        'said', 'Invoice ' || inv.number || ' marked as paid.');
END $f$;
COMMENT ON FUNCTION org.act_mark_paid(text, jsonb) IS
    'Marks one invoice as paid. Reads paid_on: the day, if given.';
```

Give the function a comment that says what it does and which values it reads.

## Putting the button on a sheet

The sheet's function returns `"actions"`:

```json
"actions": [{"label": "Mark as paid", "act": "mark_paid",
             "ask": [{"name": "paid_on", "label": "Paid on", "kind": "date",
                      "required": false}]}]
```

- `"label"`: what the button says. Two or three words that start with a verb.
- `"act"`: the function's name without `act_`.
- `"ask"`: what the button asks for before it acts. Each entry is one field: `"name"`
  is how its answer is named in `input`, `"label"` is what the person reads, `"kind"`
  is one of `text`, `long_text`, `number`, `money`, `percent`, `date`, `moment`,
  `flag`, `choice`, `email`, `phone`, `web`. A `choice` lists its `"choices"`. Leave
  `"ask"` out when there is nothing to ask.

Return the button only while it makes sense: leave "Mark as paid" off the sheet of an
invoice that is paid. The function still refuses by itself, because a sheet can be out
of date. One or two buttons on a sheet, never a row of them.

A sheet shows its first three actions as buttons and keeps any more under a menu, so put
the one a person uses most first. When an action is done, the person sees what it returned
in `"said"` and can take it back with one click.

## Putting the button on a page

An `action` block has the same keys (the guide on `pages`). The function is then
called with a NULL key, so such an action is for making something new: a new lead, a
new job. What it needs comes from `"ask"`.

## Actions and facts

When the same thing can also arrive in words ("Northstar paid 1041 this morning"), the
workspace has a rule for that fact (the guide on `facts`). Let the action and the rule
make the same changes, so the business acts the same way whether the person clicks or
types.

An action is structure. Add or change one with `propose_change`, in the same change as
the sheet or page that shows its button.
