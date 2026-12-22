-- Orbitra Migration 0029: seal webhook signing secrets and keep orb_intent.assisted_funding.
-- assisted_funding is written once at insert; NULL reads as not assisted.
-- Webhook secrets are now "v1:" + nonce + ChaCha20-Poly1305 output, keyed by ORBITRA_WEBHOOK_SECRET_KEY.
-- A secret stored in the clear by 0023 counts as exposed: it is erased and its endpoint disabled, so
-- the administrator registers it again. No release has sent a delivery, so no receiver depends on it.
-- Rollback = previous binary cannot read sealed secrets; register endpoints again.
BEGIN;
ALTER TABLE orb_intent ADD COLUMN IF NOT EXISTS assisted_funding boolean;
ALTER TABLE orb_webhook_endpoint DROP CONSTRAINT IF EXISTS orb_webhook_endpoint_secret_check;
ALTER TABLE orb_webhook_endpoint DROP CONSTRAINT IF EXISTS orb_webhook_endpoint_secret_sealed;
-- A non-superuser owner is otherwise filtered to one tenant and would update nothing.
ALTER TABLE orb_webhook_endpoint NO FORCE ROW LEVEL SECURITY;
UPDATE orb_webhook_endpoint
  SET secret = 'revoked', disabled_at = COALESCE(disabled_at, extract(epoch FROM now())::bigint)
  WHERE secret ~ '^[a-f0-9]{64}$';
ALTER TABLE orb_webhook_endpoint FORCE ROW LEVEL SECURITY;
ALTER TABLE orb_webhook_endpoint ADD CONSTRAINT orb_webhook_endpoint_secret_sealed
  CHECK (secret ~ '^v1:[a-f0-9]{120}$' OR (secret = 'revoked' AND disabled_at IS NOT NULL));
COMMIT;
