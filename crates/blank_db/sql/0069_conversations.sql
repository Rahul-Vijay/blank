-- Every turn of every person's conversation, for the admin to read. Only the admin may
-- call it: execute is kept for role org, which the admin belongs to.
CREATE FUNCTION blank.conversations()
RETURNS TABLE (person text, asked_at timestamptz, said text, answer text, state text)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = blank_core, pg_temp
AS $$
    SELECT th.person, t.created_at, t.said, t.summary, t.status
      FROM blank_core.turns t
      JOIN blank_core.threads th ON th.id = t.thread_id
     ORDER BY t.created_at DESC, t.id DESC
$$;

REVOKE ALL ON FUNCTION blank.conversations() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION blank.conversations() TO org;
