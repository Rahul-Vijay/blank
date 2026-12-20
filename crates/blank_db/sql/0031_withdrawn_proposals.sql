-- A proposal can be taken off Today for good. It stays as a record, with the time it was
-- taken off, and can no longer be approved or undone.
ALTER TABLE blank_core.proposals
    DROP CONSTRAINT proposals_status_check;
ALTER TABLE blank_core.proposals
    ADD CONSTRAINT proposals_status_check
        CHECK (status IN ('waiting', 'held', 'approved', 'failed', 'withdrawn'));
ALTER TABLE blank_core.proposals
    ADD COLUMN withdrawn_at timestamptz;
