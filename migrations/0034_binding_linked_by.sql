-- The user whose ownership proof linked the address. They may retry or reclaim a claim paid to it.
-- Existing rows stay NULL: linking the same address again (a fresh proof) records the user.
ALTER TABLE orb_account_binding ADD COLUMN linked_by uuid;
GRANT UPDATE(linked_by, verified_at) ON orb_account_binding TO orbitra_runtime;
