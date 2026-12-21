# T-SET01 · Govern inbound USDC after attribution. Quarantine unattributed funds.

E03 · B · C2 · 6 active hours · B05 · peer E08 on a distinct session · J06 J07

Read START_HERE.md, execution/prompts/E03.md, graph.yaml row T-SET01, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after TRIAL. Accept after TRIAL. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `contracts/stellar/rail-cctp/src/attribution.rs`
- `contracts/stellar/rail-cctp/src/lib.rs`
- `crates/rail-cctp/src/observe.rs`
- `tests/e03/E03-B.rs`
- `evidence/r4/tasks/T-SET01.json`
- `evidence/r4/cases/SET-01.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-SET01/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Govern inbound USDC after attribution. Quarantine unattributed funds.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Match one finalized burn nonce, forwarder mint and typed hook to one unused approved receiver. Unsolicited or two matches quarantine the balance. Replay credits zero.

- SET-01 · Govern inbound USDC after attribution. Quarantine unattributed funds. Match one finalized burn nonce, forwarder mint and typed hook to one unused approved receiver. Unsolicited or two matches quarantine the balance. Replay credits zero.

Run `bash scripts/verify-worker.sh E03` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-SET01.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
