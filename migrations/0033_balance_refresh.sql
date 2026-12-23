-- A finalized block lasts longer than the refresh interval, so a re-read of the same block
-- only renews observed_at on the row it already has.
GRANT UPDATE(observed_at) ON orb_balance_observation TO orbitra_runtime;
