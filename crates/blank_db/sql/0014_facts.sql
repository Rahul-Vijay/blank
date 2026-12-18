-- What was read from something that came in: a kind, typed values, and the words they were
-- read from. A fact changes nothing by itself. The workspace's own function for its kind
-- (see blank.handle) decides what to prepare for a person to approve.
CREATE TABLE blank_core.facts (
    id     bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    at     timestamptz NOT NULL DEFAULT now(),
    actor  text NOT NULL,
    kind   text NOT NULL CHECK (kind ~ '^[a-z][a-z0-9_]{0,47}$'),
    -- The typed values, for example {"customer": "Crestline Roof", "starts_on": "2027-01-01"}.
    data   jsonb NOT NULL CHECK (jsonb_typeof(data) = 'object'),
    -- Where it came from, in words a person reads: "Email from Tom, today at 9:12 am".
    source text NOT NULL DEFAULT '',
    -- The exact words it was read from, as pieces: [{"text": "...", "marked": true}, ...].
    quote  jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(quote) = 'array'),
    status text NOT NULL DEFAULT 'new'
           CHECK (status IN ('new', 'prepared', 'unhandled', 'failed')),
    error  text
);

-- Which fact a proposal was prepared from, if any.
ALTER TABLE blank_core.proposals
    ADD COLUMN fact_id bigint REFERENCES blank_core.facts (id);
