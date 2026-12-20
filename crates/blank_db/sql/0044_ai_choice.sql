-- The AI's model and effort chosen in Settings, as one row for the whole workspace.
CREATE TABLE blank_core.ai_choice (
    id     boolean PRIMARY KEY DEFAULT true CHECK (id),
    model  text,
    effort text
);

INSERT INTO blank_core.ai_choice (id) VALUES (true);
