# T-LIQ03 · Redistribute shortfall only with explicit consent and remaining capacity. Otherwise hold.

E02 · C · C2 · 6 active hours · C05 · peer E08 on a distinct session · J07

Read START_HERE.md, execution/prompts/E02.md, graph.yaml row T-LIQ03, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B06, GATE-C02, T-LIQ02. Accept after GATE-B06, GATE-C02, T-LIQ02. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/settlement/src/ledger.rs`
- `crates/settlement/src/lib.rs`
- `crates/settlement/src/recovery.rs`
- `tests/e02/E02-C.rs`
- `evidence/r4/tasks/T-LIQ03.json`
- `evidence/r4/cases/LIQ-03.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-LIQ03/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Redistribute shortfall only with explicit consent and remaining capacity. Otherwise hold.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Refuse shortfall transfer to another contributor without explicit redistribution permission and sufficient leftover capacity.

- LIQ-03 · Redistribute shortfall only with explicit consent and remaining capacity. Otherwise hold. Refuse shortfall transfer to another contributor without explicit redistribution permission and sufficient leftover capacity.

Run `bash scripts/verify-worker.sh E02` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-LIQ03.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
