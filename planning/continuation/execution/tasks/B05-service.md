# B05-service · Persist and enforce inbound attribution

E06 · B · C2 · 6 active hours · B05 · peer E01 on a distinct session · J06 J07

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row B05-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-SET01. Accept after T-SET01. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/b05.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0018_r4_b05.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/B05-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B05-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce inbound attribution. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- SET-01 · Govern inbound USDC after attribution. Quarantine unattributed funds. Match one finalized burn nonce, forwarder mint and typed hook to one unused approved receiver. Unsolicited or two matches quarantine the balance. Replay credits zero.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B05-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
