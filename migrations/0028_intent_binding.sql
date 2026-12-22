-- Orbitra Migration 0028: keep what intent creation bound, so a reload does not have to guess it.
-- orb_intent.bound is the full BoundIntent as JSON; orb_delegation.grant_id is the grant agent
-- intents bind. Both are written once at insert (orbitra_runtime has no UPDATE on either). Rows
-- with NULL carry no authority. Rollback = previous binary; the columns stay.
BEGIN;
ALTER TABLE orb_intent ADD COLUMN IF NOT EXISTS bound text;
ALTER TABLE orb_delegation ADD COLUMN IF NOT EXISTS grant_id text;
COMMIT;
