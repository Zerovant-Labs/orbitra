# Deterministic reducer expectations
These synthetic summaries show selected milestones, not a raw event log. Construct all intervening transitions from financial/transitions.yaml, using fixture IDs only. Replay in duplicate and with delivery observed before finality. Authoritative results must be identical. No fixture is live evidence.

| Fixture | Milestones | Gross 7 | Fee 6 | Credit 6 | Claim 6 |
|---|---|---|---|---|---|
| success | DRAFT AWAITING_APPROVAL AUTHORIZED RESERVED FINALIZED PENDING RECEIVED ACTION_PENDING COMPLETED | 10000000 | 5000 | 995000 | 0 |
| denial | DRAFT DENIED | 40000000 | 0 | 0 | 0 |
| pending | DRAFT AWAITING_APPROVAL AUTHORIZED RESERVED FINALIZED DELAYED | 20000000 | 0 | 0 | 0 |
| recoverable | DRAFT AWAITING_APPROVAL AUTHORIZED RESERVED FINALIZED RECEIVED ACTION_PENDING ACTION_FAILED RECOVERABLE | 20000000 | 10000 | 1990000 | 1990000 |
| reconciliation | DRAFT AWAITING_APPROVAL AUTHORIZED RESERVED FINALIZED RECEIVED ACTION_FAILED RECOVERABLE RECLAIMED | 20000000 | 10000 | 1990000 | 0 |
| unknown | DRAFT AWAITING_APPROVAL AUTHORIZED RESERVED PREPARED SUBMISSION_UNKNOWN | 10000000 | 0 | 0 | 0 |
