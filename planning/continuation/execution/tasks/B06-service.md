# B06-service · Persist and enforce segregated legs

E06 · B · C2 · 6 active hours · B06 · peer E01 on a distinct session · J07

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row B06-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-SET02, T-SET03, T-SET04, T-SET05, T-SET06, T-SET10, T-SET11, T-SET13, T-SET14, T-REL06. Accept after T-SET02, T-SET03, T-SET04, T-SET05, T-SET06, T-SET10, T-SET11, T-SET13, T-SET14, T-REL06. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/b06.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0019_r4_b06.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/B06-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B06-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce segregated legs. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

Run the complete Stage A set from verification/scenarios/cases.yaml using the feature list in graph.yaml for B06-service.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B06-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
