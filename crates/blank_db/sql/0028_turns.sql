-- The work a person asks the AI for. A thread is one conversation with an AI, and a turn
-- is one request in it together with what became of it.
CREATE TABLE blank_core.threads (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Which AI the thread runs on, for example 'claude'.
    agent      text NOT NULL CHECK (agent ~ '^[a-z][a-z0-9_]{0,31}$'),
    -- The AI's own name for the conversation, once it has given one. A later turn uses it
    -- to go on where the last one stopped.
    session    text,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE blank_core.turns (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    thread_id  bigint NOT NULL REFERENCES blank_core.threads (id),
    -- The id the app made when the person asked. Asking again with the same id gives the
    -- same turn back, so that nothing is ever run twice.
    request    text NOT NULL UNIQUE CHECK (request ~ '^[A-Za-z0-9_-]{8,64}$'),
    -- The person's own words.
    said       text NOT NULL CHECK (said <> ''),
    -- What the person was looking at, as the app named it: [{"kind": "today"}, ...].
    context    jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(context) = 'array'),
    status     text NOT NULL DEFAULT 'queued'
               CHECK (status IN ('queued', 'running', 'completed', 'stopped', 'failed')),
    -- What the AI is doing right now, as a short code. Only while the turn runs.
    activity   text,
    -- The AI's last words, once the turn completed.
    summary    text,
    -- Why the turn did not complete: a short code, and the same in the AI's own words.
    failure    text CHECK (failure IN ('not_installed', 'not_signed_in', 'limit', 'agent', 'restarted')),
    error      text,
    created_at timestamptz NOT NULL DEFAULT now(),
    started_at timestamptz,
    ended_at   timestamptz
);

-- The turn that has waited longest is the next to run.
CREATE INDEX turns_queued ON blank_core.turns (id) WHERE status = 'queued';
