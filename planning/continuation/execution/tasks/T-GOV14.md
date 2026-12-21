# T-GOV14 · Aggregate beneficiary exposure across aliases and split payments.

E01 · B · C2 · 6 active hours · B02 · peer E08 on a distinct session · J02 J09

Read START_HERE.md, execution/prompts/E01.md, graph.yaml row T-GOV14, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B01, T-GOV12. Accept after GATE-B01, T-GOV12. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `contracts/stellar/treasury-policy/src/dispatch.rs`
- `contracts/stellar/treasury-policy/src/lib.rs`
- `contracts/stellar/treasury-policy/src/storage.rs`
- `crates/domain/src/money.rs`
- `tests/e01/E01-B.rs`
- `evidence/r4/tasks/T-GOV14.json`
- `evidence/r4/cases/GOV-14.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-GOV14/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Aggregate beneficiary exposure across aliases and split payments.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Aliases map to one verified supplier identity. Two 60 payments exceed 100 aggregate. Missing identity blocks beneficiary-dependent approval.

- GOV-14 · Aggregate beneficiary exposure across aliases and split payments. Aliases map to one verified supplier identity. Two 60 payments exceed 100 aggregate. Missing identity blocks beneficiary-dependent approval.

Run `bash scripts/verify-worker.sh E01` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-GOV14.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
