-- Operations done together as one action (maintainer-approved,
-- 2026-12-13): a print that also rejects the rest of its series records
-- the print's id as `batch` on each of those rejects, so one Undo reverts
-- the print and the rejects together (ADR-0023). NULL for every other
-- operation, including all those journaled before this migration.

ALTER TABLE operation ADD COLUMN batch INTEGER REFERENCES operation (id);
