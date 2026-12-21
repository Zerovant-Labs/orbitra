# T-SET10 · Add bounded sponsorship. Explain payer, reserves, failures and self-pay fallback.

E02 · B · C2 · 6 active hours · B06 · peer E08 on a distinct session · J07

Read START_HERE.md, execution/prompts/E02.md, graph.yaml row T-SET10, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B05, GATE-B01, T-SET06. Accept after GATE-B05, GATE-B01, T-SET06. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `contracts/external/settlement/OrbitraVaultV2.sol`
- `contracts/external/settlement/ReferenceDepositV2.sol`
- `crates/settlement/src/ledger.rs`
- `crates/settlement/src/lib.rs`
- `crates/settlement/src/recovery.rs`
- `tests/e02/E02-B.t.sol`
- `tests/e02/E02-C.rs`
- `evidence/r4/tasks/T-SET10.json`
- `evidence/r4/cases/SET-10.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-SET10/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Add bounded sponsorship. Explain payer, reserves, failures and self-pay fallback.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Reserve sponsor allowance once. Exhausted sponsor blocks submission. Switching to self-pay drops the old approval and releases the unused reservation once.

- SET-10 · Add bounded sponsorship. Explain payer, reserves, failures and self-pay fallback. Reserve sponsor allowance once. Exhausted sponsor blocks submission. Switching to self-pay drops the old approval and releases the unused reservation once.

Run `bash scripts/verify-worker.sh E02` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-SET10.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
