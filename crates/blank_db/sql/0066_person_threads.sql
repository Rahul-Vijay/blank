-- Each conversation belongs to the person who started it. A thread from before the people
-- round belongs to the first person.
ALTER TABLE blank_core.threads ADD COLUMN person text;
UPDATE blank_core.threads SET person = 'admin';
ALTER TABLE blank_core.threads ALTER COLUMN person SET NOT NULL;
