# T-SET11 · Register adapter identities, versions and operations. Removal blocks new use.

E02 · B · C2 · 6 active hours · B06 · peer E08 on a distinct session · J07

Read START_HERE.md, execution/prompts/E02.md, graph.yaml row T-SET11, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B05, GATE-B01, T-SET10. Accept after GATE-B05, GATE-B01, T-SET10. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `contracts/external/settlement/OrbitraVaultV2.sol`
- `contracts/external/settlement/ReferenceDepositV2.sol`
- `crates/settlement/src/ledger.rs`
- `crates/settlement/src/lib.rs`
- `crates/settlement/src/recovery.rs`
- `tests/e02/E02-B.t.sol`
- `tests/e02/E02-C.rs`
- `evidence/r4/tasks/T-SET11.json`
- `evidence/r4/cases/SET-11.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-SET11/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Register adapter identities, versions and operations. Removal blocks new use.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Bind address, code hash, version and operation. Unregister before dispatch and block new work. Preserve the old beneficiary claim.

- SET-11 · Register adapter identities, versions and operations. Removal blocks new use. Bind address, code hash, version and operation. Unregister before dispatch and block new work. Preserve the old beneficiary claim.

Run `bash scripts/verify-worker.sh E02` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-SET11.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
