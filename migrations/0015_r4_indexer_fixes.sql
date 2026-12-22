-- Orbitra R4 Migration 0015: rewind tombstone, stream and generation on orb_inbox (IDXfix).
-- Additive, no new table. A rewound observation is tombstoned (rewound_by) instead of deleted; a later
-- identical re-observation clears the tombstone and bumps generation so it is posted again.
-- Rollback = stop reading/writing the columns; data and prior readers stay valid.

BEGIN;

ALTER TABLE orb_inbox
  ADD COLUMN IF NOT EXISTS stream text,
  ADD COLUMN IF NOT EXISTS rewound_by uuid,
  ADD COLUMN IF NOT EXISTS generation integer NOT NULL DEFAULT 0 CHECK (generation >= 0);

-- Column-scoped: the runtime role may flip only the tombstone and generation, never evidence columns.
GRANT UPDATE (rewound_by, generation, height, position, block_hash, observed_at) ON orb_inbox TO orbitra_runtime;

COMMIT;
