# C06-service · Persist and enforce forecasting

E06 · C · C2 · 6 active hours · C06 · peer E01 on a distinct session · J02

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row C06-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-LIQ09, T-LIQ12. Accept after T-LIQ09, T-LIQ12. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/c06.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0028_r4_c06.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/C06-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/C06-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce forecasting. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- LIQ-09 · Forecast from invoices, reservations and due dates. Compare errors to simple baseline. Forecast per asset from due invoices and unsettled allocations. Compare mean absolute error to unchanged-balance baseline on held-out dates.
- LIQ-12 · Backtest against later outcomes. Abstain on weak evidence. Models never authorize spend. Use later finalized outcomes for validation. Abstain under 30 comparable observations or without improvement on baseline. No authorization input.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/C06-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
