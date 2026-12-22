# C03-service · Persist and enforce proposal tools

E06 · C · C2 · 6 active hours · C03 · peer E01 on a distinct session · J09

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row C03-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-AGT11. Accept after T-AGT11. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/c03.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0025_r4_c03.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/C03-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/C03-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce proposal tools. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- AGT-11 · Scoped MCP read/proposal tools. Prevent prompt-driven escalation and secret leakage. Read/propose tools deny prompt-requested secret reads and privileged mutations. Verify no signer, filesystem or general URL capability.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/C03-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
