# B08-service · Persist and enforce invoice controls

E06 · B · C2 · 6 active hours · B08 · peer E01 on a distinct session · J03 J08

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row B08-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-B2B06, T-B2B07, T-B2B08, T-B2B09, T-B2B10, T-B2B13, T-B2B14. Accept after T-B2B06, T-B2B07, T-B2B08, T-B2B09, T-B2B10, T-B2B13, T-B2B14. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/b08.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0021_r4_b08.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/B08-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B08-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce invoice controls. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- B2B-06 · Supplier accepts/rejects exact terms. Reaccept edits. Supplier signs exact order revision. Reject old acceptance after price, destination or delivery change. Explicit rejection holds payment.
- B2B-07 · Match signed purchase order, invoice and accepted delivery. Show mismatches before release. Compare authenticated order, invoice and accepted delivery by supplier, lines, quantities and currency. Any mismatch blocks release.
- B2B-08 · Define milestone amounts, revisions and remainder. Reject cumulative overpayment. Milestones 30+30+40 on 100. Refuse revision to 41 on last milestone. Preserve accepted installments on amendment.
- B2B-09 · Require configured evidence threshold for conditional milestones. Hold conflicts. Require two eligible independent sources. Contradictory valid verdicts enter dispute even when count threshold is met.
- B2B-10 · CSV dry run, row errors, deduplication, batch approval digest and per-row results. Dry-run 3 CSV rows with invalid amount and duplicate. Return row numbers without writes. Change one valid row and reject stale batch digest.
- B2B-13 · Handle disputes and pre-dispatch cancellation. Explain irreversible states and post-dispatch rights. Cancel before handoff releases proven unused capacity once. Dispute after dispatch holds finance acceptance and preserves beneficiary rights.
- B2B-14 · Separate acceptance, evidence, execution and recovery deadlines. Test exact boundaries. For acceptance, evidence, execution and recovery, test one second before and exactly at each boundary. Deadlines never extinguish funded rights.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B08-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
