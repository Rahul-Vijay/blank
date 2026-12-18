-- What has been prepared for a person to approve, and what became of each.
CREATE TABLE blank_core.proposals (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    status      text NOT NULL DEFAULT 'waiting'
                CHECK (status IN ('waiting', 'held', 'approved', 'failed')),
    -- What the row says. Blank's window reads it; the database never looks inside.
    card        jsonb NOT NULL CHECK (jsonb_typeof(card) = 'object'),
    -- The row changes that approving makes (see blank.apply_changes).
    changes     jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(changes) = 'array'),
    -- The list that takes the changes back, kept while the proposal is approved.
    undo        jsonb,
    error       text,
    token       uuid,
    token_actor text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    decided_at  timestamptz
);
