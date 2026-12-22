# T-REL08 · Rehearse historical upgrade. Compare authorization, events, balances, unresolved claims and storage.

E01 · B · C2 · 6 active hours · B01 · peer E08 on a distinct session · J09

Read START_HERE.md, execution/prompts/E01.md, graph.yaml row T-REL08, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after TRIAL, T-GOV20. Accept after TRIAL, T-GOV20. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `contracts/stellar/treasury-policy/src/dispatch.rs`
- `contracts/stellar/treasury-policy/src/lib.rs`
- `contracts/stellar/treasury-policy/src/storage.rs`
- `crates/domain/src/money.rs`
- `tests/e01/E01-B.rs`
- `evidence/r4/tasks/T-REL08.json`
- `evidence/r4/cases/REL-08.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-REL08/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Rehearse historical upgrade. Compare authorization, events, balances, unresolved claims and storage.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay previous deployed history on isolated fork, compare storage, auth decisions, balances and claim recovery. Block unexplained change.

- REL-08 · Rehearse historical upgrade. Compare authorization, events, balances, unresolved claims and storage. Replay previous deployed history on isolated fork, compare storage, auth decisions, balances and claim recovery. Block unexplained change.

Run `bash scripts/verify-worker.sh E01` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-REL08.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
