-- How a person arranged a list's columns for themselves: one look per list, in Blank's
-- own table. A look is the person's, never the AI's: role org cannot write here, and reads
-- one list's look through blank.list_look and nothing else of Blank's.
-- A look holds "order" (the view's own column names, in the order to show them), "hidden"
-- (the view's own column names the person hid) and "labels" (a column's own name to the
-- name the person gave it).

CREATE TABLE blank_core.list_looks (
    list_id  text PRIMARY KEY,
    look     jsonb NOT NULL DEFAULT '{}'::jsonb,
    set_at   timestamptz NOT NULL DEFAULT now()
);

-- One list's look, or NULL when the person has not arranged it.
CREATE FUNCTION blank.list_look(list_id text) RETURNS jsonb
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
    SELECT l.look
      FROM blank_core.list_looks l
     WHERE l.list_id = list_look.list_id
$$;

REVOKE ALL ON TABLE blank_core.list_looks FROM PUBLIC;
REVOKE ALL ON TABLE blank_core.list_looks FROM org;
REVOKE ALL ON FUNCTION blank.list_look(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.list_look(text) TO org;
