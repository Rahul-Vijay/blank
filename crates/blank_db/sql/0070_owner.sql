-- The Blank account that owns this workspace, as one row once an account has claimed it.
CREATE TABLE blank_core.owner (
    id      boolean PRIMARY KEY DEFAULT true CHECK (id),
    account text NOT NULL,
    email   text,
    name    text
);
