# R4 restore rehearsal (A02)

Local, isolated, fixture data. No production backup and no operator took part.

- `scripts/restore-check.sh`: exit 0, 5 s. Tampered backup rejected. 107/107 tables and forced RLS matched. Indexer checkpoint seq=1004 resumed.
- `scripts/test-db.sh`: exit 0, 103 s. An unknown submission stays blocked across restart.
- RPO: not measured. RTO: only the 5 s script time above.

Residual risk: restore time at real data size and with a human operator is unknown.
