-- Orbitra Migration 0032: keep the proposer's signed reserve authorization with its intent (D-079c).
-- JSON holding digest, contract, operator, proposer, nonce, expiry and the ed25519 signature.
-- The signature only authorizes `reserve` with these exact arguments on this network, once.
-- Rollback = drop the column; the proposer signs again.
-- One transaction, so the column stands for the grant in the existence check.
BEGIN;
ALTER TABLE orb_intent ADD COLUMN IF NOT EXISTS proposer_auth text;
GRANT UPDATE (proposer_auth) ON orb_intent TO orbitra_runtime;
COMMIT;
