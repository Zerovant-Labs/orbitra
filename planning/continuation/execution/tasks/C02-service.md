# C02-service · Persist and enforce valuation and stress

E06 · C · C2 · 6 active hours · C02 · peer E01 on a distinct session · J02

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row C02-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-GOV13, T-GOV19, T-RISK06, T-RISK17. Accept after T-GOV13, T-GOV19, T-RISK06, T-RISK17. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/c02.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0024_r4_c02.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/C02-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/C02-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce valuation and stress. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- GOV-13 · Weekly/monthly limits specify timezone, reset and overlap. Use UTC Monday 00:00 and first-of-month 00:00 inclusive resets. Intersect daily, weekly and monthly limits across leap day.
- GOV-19 · Multi-asset issuer identity, units, valuation freshness and exposure conversion. Two issuers share a ticker. Keep independent balances, convert liabilities upward with approved fresh observations only. Stale price blocks dependent spend.
- RISK-06 · Define concentration denominator. Handle missing valuations and zero total. Divide finalized exposure by valued total for same snapshot only. Zero total or unknown valuation yields unknown and no dependent approval.
- RISK-17 · Stress delayed funds, fee spikes and simultaneous claims. Report liquid shortfalls. Delay all receipts and double gas while all open claims execute. Report per-asset liquid shortfall, excluding unavailable balances.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/C02-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
