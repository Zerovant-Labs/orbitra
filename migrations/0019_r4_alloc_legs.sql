-- Orbitra R4 Migration 0019: one HELD allocation per payment leg instead of per invoice (APIfix2, A64).
-- A plan holds one allocation per leg, so the 0010 index refused every multi-leg plan.
-- The replacement guard: held amounts of an invoice never exceed what is still owed, checked at commit
-- under the invoice row lock because one operation moves both the invoice and its allocations.
-- No table or column change. Idempotent. Existing rows already satisfy both rules (at most one HELD).
-- Rollback = stop binding plans; the 0010 index can return once no invoice has two HELD legs.
BEGIN;

DROP INDEX IF EXISTS orb_allocation_one_held;
CREATE UNIQUE INDEX IF NOT EXISTS orb_allocation_leg_held
  ON orb_allocation (invoice_id, leg_id) WHERE state = 'HELD';

CREATE OR REPLACE FUNCTION orb_allocation_within_owed() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  owed numeric;
  held numeric;
BEGIN
  SELECT outstanding INTO owed FROM orb_invoice WHERE id = NEW.invoice_id FOR UPDATE;
  SELECT coalesce(sum(amount), 0) INTO held
    FROM orb_allocation WHERE invoice_id = NEW.invoice_id AND state = 'HELD';
  IF owed IS NULL OR held > owed THEN
    RAISE EXCEPTION 'held allocations exceed the amount owed on invoice %', NEW.invoice_id
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NULL;
END
$$;

DROP TRIGGER IF EXISTS orb_allocation_within_owed ON orb_allocation;
CREATE CONSTRAINT TRIGGER orb_allocation_within_owed
  AFTER INSERT OR UPDATE ON orb_allocation
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW EXECUTE FUNCTION orb_allocation_within_owed();

COMMIT;
