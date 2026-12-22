# C02-screen · Expose consent, limits and proof for valuation and stress

E08 · C · C2 · 6 active hours · C02 · peer E01 on a distinct session · J02

Read START_HERE.md, execution/prompts/E08.md, graph.yaml row C02-screen, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after C02-SDK. Accept after C02-SDK. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `apps/web/src/client.ts`
- `apps/web/src/ui/app-shell.tsx`
- `apps/web/src/ui/views/c02.tsx`
- `docs/ROADMAP.md`
- `tests/e08/E08-E.spec.ts`
- `evidence/r4/tasks/C02-screen.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/C02-screen/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Expose consent, limits and proof for valuation and stress. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the screen. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- GOV-13 · Weekly/monthly limits specify timezone, reset and overlap. Use UTC Monday 00:00 and first-of-month 00:00 inclusive resets. Intersect daily, weekly and monthly limits across leap day.
- GOV-19 · Multi-asset issuer identity, units, valuation freshness and exposure conversion. Two issuers share a ticker. Keep independent balances, convert liabilities upward with approved fresh observations only. Stale price blocks dependent spend.
- RISK-06 · Define concentration denominator. Handle missing valuations and zero total. Divide finalized exposure by valued total for same snapshot only. Zero total or unknown valuation yields unknown and no dependent approval.
- RISK-17 · Stress delayed funds, fee spikes and simultaneous claims. Report liquid shortfalls. Delay all receipts and double gas while all open claims execute. Report per-asset liquid shortfall, excluding unavailable balances.

Run `bash scripts/verify-worker.sh E08` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/C02-screen.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
