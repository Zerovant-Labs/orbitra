# T-SET12 · Integrate one reviewed external deposit protocol. Prove beneficiary credit by balance delta.

E02 · C · C2 · 6 active hours · C01 · peer E08 on a distinct session · J06

Read START_HERE.md, execution/prompts/E02.md, graph.yaml row T-SET12, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B06. Accept after GATE-B06. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `contracts/external/settlement/DepositAdapter.sol`
- `crates/settlement/src/ledger.rs`
- `crates/settlement/src/lib.rs`
- `crates/settlement/src/recovery.rs`
- `tests/e02/E02-B.t.sol`
- `tests/e02/E02-C.rs`
- `evidence/r4/tasks/T-SET12.json`
- `evidence/r4/cases/SET-12.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-SET12/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Integrate one reviewed external deposit protocol. Prove beneficiary credit by balance delta.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Require one human-approved protocol deployment with independently queried beneficiary share increase. Missing authenticated market or unchanged credit fails qualification.

- SET-12 · Integrate one reviewed external deposit protocol. Prove beneficiary credit by balance delta. Require one human-approved protocol deployment with independently queried beneficiary share increase. Missing authenticated market or unchanged credit fails qualification.

Run `bash scripts/verify-worker.sh E02` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-SET12.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
