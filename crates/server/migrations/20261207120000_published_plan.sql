-- Published plan of ADR 0010 (docs/adr/0010-published-plan-and-snapshot-etag.md).
--
-- `plan_revision.plan` holds the plan part of the snapshot of a published
-- revision as JSON: a `Snapshot` with empty `qr_codes`, `items`, `placements`
-- and `closures`, keys being database IDs. The API and the server router read
-- only this column; the plan tables are the draft.
--
-- It is set exactly when `status = published`. No published revision exists
-- before this migration, so no data has to be converted; SQLite checks the
-- new CHECKs against the existing rows, and a draft has no plan.
ALTER TABLE plan_revision
    ADD COLUMN plan TEXT
        CHECK (json_valid(plan))
        CHECK ((status = 'published') = (plan IS NOT NULL));
