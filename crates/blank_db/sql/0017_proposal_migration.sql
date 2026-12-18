-- A prepared row can stand for a change to the workspace's structure. Approving the row
-- applies that change, and undoing the row undoes it.
ALTER TABLE blank_core.proposals
    ADD COLUMN migration_id bigint UNIQUE REFERENCES blank_core.migrations (id);
