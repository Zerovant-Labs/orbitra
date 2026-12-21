# T-LIQ04 · Return exact eligible unused funds to actual contributors. Distinguish destination reclaim.

E02 · C · C2 · 6 active hours · C05 · peer E08 on a distinct session · J07

Read START_HERE.md, execution/prompts/E02.md, graph.yaml row T-LIQ04, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B06, GATE-C02, T-LIQ03. Accept after GATE-B06, GATE-C02, T-LIQ03. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/settlement/src/ledger.rs`
- `crates/settlement/src/lib.rs`
- `crates/settlement/src/recovery.rs`
- `tests/e02/E02-C.rs`
- `evidence/r4/tasks/T-LIQ04.json`
- `evidence/r4/cases/LIQ-04.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-LIQ04/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Return exact eligible unused funds to actual contributors. Distinguish destination reclaim.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Return unused 3 to actual contributor in original asset with one refund event. Destination reclaim cannot satisfy a source refund.

- LIQ-04 · Return exact eligible unused funds to actual contributors. Distinguish destination reclaim. Return unused 3 to actual contributor in original asset with one refund event. Destination reclaim cannot satisfy a source refund.

Run `bash scripts/verify-worker.sh E02` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-LIQ04.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
