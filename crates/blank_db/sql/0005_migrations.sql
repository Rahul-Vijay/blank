-- Changes to the org schema that an AI proposed, and what became of each.
CREATE TABLE blank_core.migrations (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title       text NOT NULL,
    up_sql      text NOT NULL,
    down_sql    text NOT NULL,
    status      text NOT NULL DEFAULT 'proposed'
                CHECK (status IN ('proposed', 'applied', 'undone', 'rejected', 'failed')),
    preview     jsonb NOT NULL,
    error       text,
    apply_order bigint,
    token       uuid,
    token_actor text,
    proposed_at timestamptz NOT NULL DEFAULT now(),
    decided_at  timestamptz,
    undone_at   timestamptz
);

-- Gives each applied migration its place in the order they were applied.
CREATE SEQUENCE blank_core.migration_apply_order;
