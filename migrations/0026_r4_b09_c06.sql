-- Orbitra R4 Migration 0026: forecasts (C06-service). B09-service adds no durable state.
-- Adds 1 table (88 -> 89) and changes no existing table. A forecast is advisory and append-only; its
-- outcome is read from later balance observations and is never stored here. Times are UTC epoch
-- seconds, amounts whole atomic units. Rollback = stop routing the module; the rows stay.
BEGIN;

CREATE TABLE IF NOT EXISTS orb_forecast (
  id uuid PRIMARY KEY,
  org_id uuid NOT NULL REFERENCES orb_organization(id),
  treasury_id uuid NOT NULL,
  asset text NOT NULL,
  horizon_days integer NOT NULL CHECK (horizon_days BETWEEN 1 AND 90),
  made_day bigint NOT NULL,
  made_at bigint NOT NULL,
  horizon_at bigint NOT NULL CHECK (horizon_at > made_at),
  -- The accounts summed into `balance`; the outcome must observe the same ones.
  accounts uuid[] NOT NULL,
  balance numeric(38,0) NOT NULL CHECK (balance >= 0),
  outflows numeric(38,0) NOT NULL CHECK (outflows >= 0),
  -- One per day, so one outcome cannot be counted as many observations.
  UNIQUE (org_id, treasury_id, asset, horizon_days, made_day),
  FOREIGN KEY (org_id, treasury_id) REFERENCES orb_treasury(org_id, id)
);

ALTER TABLE orb_forecast ENABLE ROW LEVEL SECURITY;
ALTER TABLE orb_forecast FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant ON orb_forecast;
CREATE POLICY tenant ON orb_forecast
  USING (org_id = nullif(current_setting('orbitra.org', true), '')::uuid)
  WITH CHECK (org_id = nullif(current_setting('orbitra.org', true), '')::uuid);
GRANT SELECT, INSERT ON orb_forecast TO orbitra_runtime;

COMMIT;
